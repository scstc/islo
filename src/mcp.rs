//! 岛仔的本地 MCP 入口。stdio 子进程只转发有类型的请求，由岛仔实例执行。
use crate::app::{App, Phase, CALENDAR_PAGE, FOCUS_PAGE, TODO_PAGE};
use crate::model::{self, TodoItem};
use chrono::{Local, NaiveDate, NaiveDateTime, TimeZone};
use eframe::egui;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    fs,
    io::{self, BufRead, BufReader, Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    path::PathBuf,
    sync::{atomic::{AtomicBool, Ordering}, mpsc, Arc},
    time::{Duration, Instant},
};

const MAX_FRAME: u64 = 128 * 1024;
const CALL_TIMEOUT: Duration = Duration::from_secs(2);
const SOCKET_TIMEOUT: Duration = Duration::from_secs(3);
fn inactive() -> &'static str {
    crate::tr!("请启动 islo，并在「设置 → 通用 → MCP 接入」启用服务。", "Start islo and enable MCP access under Settings → General.")
}
const PROTOCOL: &str = "2025-11-25";
type Outcome = Result<Value, String>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Permissions {
    pub todo_write: bool,
    pub calendar_read: bool,
    pub focus_control: bool,
}

impl Permissions {
    pub(crate) const ALL: Self = Self { todo_write: true, calendar_read: true, focus_control: true };

    pub(crate) fn enabled(self) -> bool {
        self.todo_write || self.calendar_read || self.focus_control
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "tool", content = "arguments", rename_all = "snake_case")]
enum Request {
    AddTodo(TodoArgs),
    ListCalendar(CalendarArgs),
    FocusTimer(FocusArgs),
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct TodoArgs {
    text: String,
    remind_at: Option<String>,
    request_id: Option<String>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct CalendarArgs {
    date: Option<String>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct FocusArgs {
    action: FocusAction,
    minutes: Option<u32>,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum FocusAction {
    Status,
    Start,
    Pause,
    Reset,
}

impl App {
    fn handle_mcp(&mut self, request: Request) -> Outcome {
        match request {
            Request::AddTodo(args) if self.settings.mcp.todo_write && self.module_on(TODO_PAGE) =>
                self.mcp_add_todo(args),
            Request::ListCalendar(args) if self.settings.mcp.calendar_read && self.module_on(CALENDAR_PAGE) =>
                self.mcp_calendar(args),
            Request::FocusTimer(args) if self.settings.mcp.focus_control && self.module_on(FOCUS_PAGE) =>
                self.mcp_focus(args),
            _ => Err(crate::tr!("对应功能或 AI 接入权限已关闭。", "The feature or AI access permission is disabled.").into()),
        }
    }

    fn mcp_add_todo(&mut self, args: TodoArgs) -> Outcome {
        let text = args.text.replace(['\n', '\r'], " ");
        let text = text.trim();
        if text.is_empty() || text.chars().count() > 300 || text.chars().any(char::is_control) {
            return Err(crate::tr!("待办内容应为 1–300 个可显示字符。", "A task must contain 1–300 printable characters.").into());
        }
        if args.request_id.as_ref().is_some_and(|id| {
            id.is_empty() || id.len() > 80
                || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        }) {
            return Err(crate::tr!("request_id 应为 1–80 个英文字母、数字、连字符、下划线或点。", "request_id must contain 1–80 ASCII letters, digits, hyphens, underscores or periods.").into());
        }
        if let Some(id) = &args.request_id {
            if let Some(item) = self.todos.items.iter().find(|item| item.request_id.as_ref() == Some(id)) {
                return Ok(todo_result(item, false, self.settings.notifications));
            }
        }
        let due = args.remind_at.as_deref().map(|value| {
            let time = NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M")
                .ok().filter(|time| time.format("%Y-%m-%d %H:%M").to_string() == value)
                .and_then(|time| Local.from_local_datetime(&time).single())
                .ok_or(crate::tr!("提醒时间应是有效的本机时间，格式为 YYYY-MM-DD HH:MM。", "Use a valid local reminder time, formatted YYYY-MM-DD HH:MM."))?;
            if time <= Local::now() {
                return Err(crate::tr!("提醒时间已经过了，请提供未来的时间。", "The reminder time has passed. Enter a future time."));
            }
            Ok(value.to_owned())
        }).transpose()?;

        let item = TodoItem { due, request_id: args.request_id, ..TodoItem::new(text) };
        // 与 CLI 共用校验，保存成功后再替换界面中的待办列表。
        let mut next = self.todos.clone();
        let index = crate::agent_commands::append_task(&mut next, item).map_err(|error| {
            match error.as_str() {
                "Task limit reached" => crate::tr!("待办数量已达上限。", "Task limit reached.").to_owned(),
                "Reserved task prefix: @due:" => crate::tr!("待办内容不能以保留前缀 @due: 开头。", "Task text cannot start with the reserved prefix @due:.").to_owned(),
                _ => crate::tr!("待办内容或提醒时间无效。", "Invalid task text or reminder time.").to_owned(),
            }
        })?;
        next.save_to(&model::config_dir().join("todo.txt"))
            .map_err(|_| crate::tr!("无法保存待办，请检查数据目录。", "Could not save the task. Check the data directory.").to_owned())?;
        let result = todo_result(&next.items[index], true, self.settings.notifications);
        self.todos = next;
        Ok(result)
    }

    fn mcp_calendar(&self, args: CalendarArgs) -> Outcome {
        let day = match args.date {
            Some(date) => NaiveDate::parse_from_str(&date, "%Y-%m-%d")
                .ok().filter(|d| d.format("%Y-%m-%d").to_string() == date)
                .ok_or(crate::tr!("日程日期格式为 YYYY-MM-DD。", "Use YYYY-MM-DD for the calendar date."))?,
            None => Local::now().date_naive(),
        };
        let entries = self.calendar_entries(day);
        let events: Vec<_> = entries.iter().take(100).map(|entry| {
            let event = entry.event;
            let local = |seconds| Local.timestamp_opt(seconds, 0).single().map(|t| t.to_rfc3339());
            json!({
                "title": event.title.chars().take(240).collect::<String>(),
                "start": local(event.start),
                "end": event.end.and_then(local),
                "all_day": event.all_day,
            })
        }).collect();
        Ok(json!({"date": day.to_string(), "events": events, "from_local_cache": true, "truncated": entries.len() > events.len()}))
    }

    fn mcp_focus(&mut self, args: FocusArgs) -> Outcome {
        if let Some(minutes) = args.minutes {
            if args.action != FocusAction::Start || !(1..=180).contains(&minutes) {
                return Err(crate::tr!("仅 start 可带 minutes，范围为 1–180。", "Only start accepts minutes, between 1 and 180.").into());
            }
            self.pomo.phase = Phase::Focus;
            self.pomo.reset_remaining((minutes * 60) as f32);
        }
        match args.action {
            FocusAction::Start => self.set_focus_running(true),
            FocusAction::Pause => self.set_focus_running(false),
            FocusAction::Reset => {
                self.pomo.reset_remaining(self.phase_secs(self.pomo.phase));
                self.pomo.running = false;
            }
            FocusAction::Status => {}
        }
        Ok(json!({
            "phase": match self.pomo.phase { Phase::Focus => "focus", Phase::Rest => "rest" },
            "running": self.pomo.running,
            "remaining_seconds": self.pomo.remaining.ceil() as u32,
        }))
    }
}

fn todo_result(item: &TodoItem, created: bool, reminders_enabled: bool) -> Value {
    json!({
        "created": created,
        "text": item.text,
        "remind_at": item.due,
        "request_id": item.request_id,
        "reminders_enabled": reminders_enabled,
    })
}

#[derive(Serialize, Deserialize)]
struct Endpoint {
    port: u16,
    token: String,
}

#[derive(Serialize, Deserialize)]
struct Envelope {
    token: String,
    request: Request,
}

struct Pending {
    request: Request,
    expires: Instant,
    reply: mpsc::Sender<Outcome>,
}

struct Bridge {
    receiver: mpsc::Receiver<Pending>,
    path: PathBuf,
    address: SocketAddr,
    stopping: Arc<AtomicBool>,
}

impl Bridge {
    fn start(ctx: egui::Context) -> io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let address = listener.local_addr()?;
        let mut secret = [0u8; 32];
        ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut secret)
            .map_err(|_| io::Error::other(crate::tr!("无法生成本机 MCP 凭据", "Could not generate local MCP credentials")))?;
        let token = secret.iter().map(|b| format!("{b:02x}")).collect::<String>();
        let path = endpoint_path();
        fs::create_dir_all(model::config_dir())?;
        model::atomic_write(&path, &serde_json::to_vec(&Endpoint { port: address.port(), token: token.clone() })?)?;
        let stopping = Arc::new(AtomicBool::new(false));
        let stop = stopping.clone();
        let (sender, receiver) = mpsc::sync_channel(1);
        std::thread::Builder::new().name("islo-mcp".into()).spawn(move || {
            for stream in listener.incoming() {
                if stop.load(Ordering::Acquire) {
                    break;
                }
                if let Ok(stream) = stream {
                    let _ = handle_bridge(stream, &token, &sender, &ctx);
                }
            }
        }).inspect_err(|_| { let _ = fs::remove_file(&path); })?;
        Ok(Self { receiver, path, address, stopping })
    }
}

impl Drop for Bridge {
    fn drop(&mut self) {
        self.stopping.store(true, Ordering::Release);
        // 唤醒阻塞中的 accept。没有请求时，监听线程不进行轮询。
        let _ = TcpStream::connect_timeout(&self.address, Duration::from_millis(50));
        let _ = fs::remove_file(&self.path);
    }
}

/// 由岛仔界面线程在一帧结束后同步权限并处理请求。
#[derive(Default)]
pub struct Host {
    enabled: bool,
    bridge: Option<Bridge>,
}

impl Host {
    pub fn poll(&mut self, app: &mut App, ctx: &egui::Context, screen_locked: bool) {
        let enabled = app.settings.mcp.enabled();
        if enabled != self.enabled {
            self.enabled = enabled;
            self.bridge = if enabled {
                match Bridge::start(ctx.clone()) {
                    Ok(bridge) => Some(bridge),
                    Err(_) => {
                        app.say(crate::tr!("AI 接入启动失败，请重新启用权限。", "AI access could not start. Re-enable the permission."));
                        None
                    }
                }
            } else {
                None
            };
        }
        if let Some(pending) = self.bridge.as_ref().and_then(|bridge| bridge.receiver.try_recv().ok()) {
            let result = if screen_locked {
                Err(crate::tr!("请解锁 Windows 后重试。", "Unlock Windows and try again.").into())
            } else if Instant::now() >= pending.expires {
                Err(crate::tr!("islo响应超时，请重试。", "islo timed out. Try again.").into())
            } else {
                app.handle_mcp(pending.request)
            };
            let _ = pending.reply.send(result);
            ctx.request_repaint();
        }
    }
}

fn endpoint_path() -> PathBuf {
    model::config_dir().join("mcp-session.json")
}

fn set_timeouts(stream: &TcpStream) -> io::Result<()> {
    stream.set_read_timeout(Some(SOCKET_TIMEOUT))?;
    stream.set_write_timeout(Some(SOCKET_TIMEOUT))
}

fn read_frame(reader: &mut impl BufRead, bytes: &mut Vec<u8>) -> io::Result<bool> {
    bytes.clear();
    let size = reader.take(MAX_FRAME + 1).read_until(b'\n', bytes)?;
    if size as u64 > MAX_FRAME {
        return Err(io::Error::new(io::ErrorKind::InvalidData, crate::tr!("MCP 消息过长", "MCP message is too long")));
    }
    Ok(size != 0)
}

fn handle_bridge(mut stream: TcpStream, token: &str, sender: &mpsc::SyncSender<Pending>, ctx: &egui::Context) -> io::Result<()> {
    set_timeouts(&stream)?;
    let mut bytes = Vec::new();
    read_frame(&mut BufReader::new(&mut stream), &mut bytes)?;
    let envelope: Envelope = serde_json::from_slice(&bytes)?;
    if envelope.token != token {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, crate::tr!("本机 MCP 凭据无效", "Invalid local MCP credentials")));
    }
    let (reply, result) = mpsc::channel();
    sender.try_send(Pending { request: envelope.request, expires: Instant::now() + CALL_TIMEOUT, reply })
        .map_err(|_| io::Error::other(crate::tr!("islo正忙", "islo is busy")))?;
    ctx.request_repaint_of(egui::ViewportId::ROOT);
    let response = result.recv_timeout(CALL_TIMEOUT).unwrap_or_else(|_| Err(crate::tr!("islo响应超时，请重试。", "islo timed out. Try again.").into()));
    write_frame(&mut stream, &response)
}

fn write_frame(writer: &mut impl Write, payload: &impl Serialize) -> io::Result<()> {
    serde_json::to_writer(&mut *writer, payload)?;
    writer.write_all(b"\n")?;
    writer.flush()
}

fn call_island(request: Request) -> Outcome {
    fn send(request: Request) -> io::Result<Outcome> {
        let endpoint: Endpoint = serde_json::from_reader(fs::File::open(endpoint_path())?.take(4096))?;
        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, endpoint.port));
        let mut stream = TcpStream::connect_timeout(&address, Duration::from_millis(300))?;
        set_timeouts(&stream)?;
        write_frame(&mut stream, &Envelope { token: endpoint.token, request })?;
        let mut bytes = Vec::new();
        read_frame(&mut BufReader::new(stream), &mut bytes)?;
        Ok(serde_json::from_slice(&bytes)?)
    }
    send(request).unwrap_or_else(|_| Err(inactive().into()))
}

pub(crate) fn client_config(codex: bool) -> String {
    let path = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("islo.exe"));
    let path = path.to_string_lossy();
    if codex {
        format!("[mcp_servers.islo]\ncommand = {}\nargs = [\"--mcp\"]\n", json!(path))
    } else {
        serde_json::to_string_pretty(&json!({"mcpServers":{"islo":{"command":path,"args":["--mcp"]}}})).unwrap()
    }
}

fn tool_list() -> Value {
    json!({"tools": [
        {"name":"add_todo", "description":crate::tr!("在islo新增待办。可设本机时间的到期提醒。", "Add a task to islo, optionally with a local-time due reminder."),
         "inputSchema":{"type":"object","additionalProperties":false,"required":["text"],"properties":{
             "text":{"type":"string","minLength":1,"maxLength":300},
             "remind_at":{"type":"string","description":crate::tr!("可选。未来的本机时间，格式 YYYY-MM-DD HH:MM。", "Optional future local time, formatted YYYY-MM-DD HH:MM.")},
             "request_id":{"type":"string","maxLength":80,"description":crate::tr!("可选。逻辑请求的唯一 ID，重试时复用以避免重复添加。", "Optional unique ID for a logical request. Reuse it when retrying to avoid duplicates.")}
         }}, "annotations":{"readOnlyHint":false,"destructiveHint":false,"openWorldHint":false}},
        {"name":"list_calendar", "description":crate::tr!("查询islo已加载的本机日程、同步日历和邮件邀请，默认今天。只查询当前缓存。", "List already-loaded local events, synchronized calendars and emailed invitations in islo. Defaults to today and reads the current cache."),
         "inputSchema":{"type":"object","additionalProperties":false,"properties":{
             "date":{"type":"string","description":crate::tr!("本机日期，格式 YYYY-MM-DD，省略时查询今天。", "Local date formatted YYYY-MM-DD. Defaults to today.")}
         }}, "annotations":{"readOnlyHint":true,"openWorldHint":false}},
        {"name":"focus_timer", "description":crate::tr!("查看、开始或继续、暂停、重置islo当前的番茄计时。start 带 minutes 会开始一轮新的专注。", "View, start or resume, pause, or reset the current focus timer in islo. Start with minutes to begin a new focus session."),
         "inputSchema":{"type":"object","additionalProperties":false,"required":["action"],"properties":{
             "action":{"type":"string","enum":["status","start","pause","reset"]},
             "minutes":{"type":"integer","minimum":1,"maximum":180,"description":crate::tr!("可选，仅用于 start。", "Optional, for start only.")}
         }}, "annotations":{"readOnlyHint":false,"destructiveHint":false,"openWorldHint":false}}
    ]})
}

fn tool_call(params: &Value, dispatch: impl FnOnce(Request) -> Outcome) -> Value {
    let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
    let outcome = match params["name"].as_str() {
        Some("add_todo") => serde_json::from_value(args).map(Request::AddTodo),
        Some("list_calendar") => serde_json::from_value(args).map(Request::ListCalendar),
        Some("focus_timer") => serde_json::from_value(args).map(Request::FocusTimer),
        _ => return json!({"content":[{"type":"text","text":crate::tr!("未知的islo工具。", "Unknown islo tool.")}],"isError":true}),
    }.map_err(|_| crate::tr!("工具参数无效，请核对参数名、值和类型。", "Invalid tool arguments. Check the parameter names, values and types.").to_owned()).and_then(dispatch);
    match outcome {
        Ok(value) => json!({"content":[{"type":"text","text":value.to_string()}],"structuredContent":value}),
        Err(message) => json!({"content":[{"type":"text","text":message}],"isError":true}),
    }
}

#[derive(Default)]
struct Session {
    negotiated: bool,
    ready: bool,
}

impl Session {
    fn message(&mut self, bytes: &[u8], dispatch: impl FnOnce(Request) -> Outcome) -> Option<Value> {
        let error = |id, code, message| json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}});
        let Ok(message) = serde_json::from_slice::<Value>(bytes) else {
            return Some(error(Value::Null, -32700, "Parse error"));
        };
        let id = message.get("id").cloned();
        let method = message["method"].as_str();
        if message["jsonrpc"] != "2.0" || method.is_none()
            || id.as_ref().is_some_and(|id| !id.is_string() && id.as_i64().is_none() && id.as_u64().is_none())
        {
            return Some(error(Value::Null, -32600, "Invalid request"));
        }
        let method = method.unwrap();
        let Some(id) = id else {
            if self.negotiated && method == "notifications/initialized" {
                self.ready = true;
            }
            return None;
        };
        let result = match method {
            "initialize" => {
                let Some(version) = message["params"]["protocolVersion"].as_str() else {
                    return Some(error(id, -32602, "Missing protocol version"));
                };
                self.negotiated = true;
                let version = match version {
                    "2024-11-05" | "2025-03-26" | "2025-06-18" | PROTOCOL => version,
                    _ => PROTOCOL,
                };
                json!({"protocolVersion":version, "capabilities":{"tools":{}},
                       "serverInfo":{"name":"islo","title":"islo","version":env!("ISLO_APP_VERSION")}})
            }
            "ping" => json!({}),
            "tools/list" if self.ready => tool_list(),
            "tools/call" if self.ready => tool_call(&message["params"], dispatch),
            "tools/list" | "tools/call" => return Some(error(id, -32002, "Server not initialized")),
            _ => return Some(error(id, -32601, "Method not found")),
        };
        Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
    }
}

pub fn run_stdio() -> io::Result<()> {
    crate::locale::set(model::Settings::load().language);
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    let mut session = Session::default();
    let mut bytes = Vec::new();
    while read_frame(&mut input, &mut bytes)? {
        crate::locale::set(model::Settings::load().language);
        if let Some(reply) = session.message(&bytes, call_island) {
            write_frame(&mut output, &reply)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Options;

    #[test]
    fn stdio_negotiates_and_routes_valid_tools() {
        let mut session = Session::default();
        let rejected = session.message(br#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#, |_| unreachable!()).unwrap();
        assert_eq!(rejected["error"]["code"], -32002);
        let initialize = session.message(br#"{"jsonrpc":"2.0","id":2,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#, |_| unreachable!()).unwrap();
        assert_eq!(initialize["result"]["protocolVersion"], "2025-06-18");
        assert_eq!(initialize["result"]["serverInfo"]["name"], "islo");
        assert_eq!(initialize["result"]["serverInfo"]["version"], env!("ISLO_APP_VERSION"));
        assert!(session.message(br#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#, |_| unreachable!()).is_none());
        let list = session.message(br#"{"jsonrpc":"2.0","id":3,"method":"tools/list"}"#, |_| unreachable!()).unwrap();
        assert_eq!(list["result"]["tools"].as_array().unwrap().len(), 3);
        let call = session.message(br#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"focus_timer","arguments":{"action":"start","minutes":25}}}"#, |request| {
            assert!(matches!(request, Request::FocusTimer(FocusArgs { action: FocusAction::Start, minutes: Some(25) })));
            Ok(json!({"running":true}))
        }).unwrap();
        assert_eq!(call["result"]["structuredContent"]["running"], true);
        let invalid = session.message(br#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"add_todo","arguments":{"text":123}}}"#, |_| unreachable!()).unwrap();
        assert_eq!(invalid["result"]["isError"], true);
    }

    #[test]
    fn app_commands_honor_permissions_and_preserve_existing_todos() {
        let _lock = crate::ui_tests::ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let previous = std::env::var_os("ISLO_DATA_DIR");
        let directory = std::env::temp_dir().join(format!("islo-mcp-test-{}", std::process::id()));
        std::env::set_var("ISLO_DATA_DIR", &directory);
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Options { fetch_lyrics: false, ..Default::default() });

        let today = Local::now().date_naive();
        let mut meeting = crate::local_calendar::Draft::new(today);
        meeting.title = "项目会议".into();
        let event_day = meeting.start_date.clone();
        app.calendar.local.push(meeting.entry().unwrap());
        let date = || Request::ListCalendar(CalendarArgs { date: Some(event_day.clone()) });
        assert!(app.handle_mcp(date()).is_err());
        app.settings.mcp.calendar_read = true;
        assert_eq!(app.handle_mcp(date()).unwrap()["events"][0]["title"], "项目会议");

        let focus = |action, minutes| Request::FocusTimer(FocusArgs { action, minutes });
        app.settings.mcp.focus_control = true;
        assert!(app.handle_mcp(focus(FocusAction::Start, Some(181))).is_err());
        assert_eq!(app.handle_mcp(focus(FocusAction::Start, Some(25))).unwrap()["remaining_seconds"], 1500);
        assert_eq!(app.handle_mcp(focus(FocusAction::Pause, None)).unwrap()["running"], false);
        assert!(app.handle_mcp(focus(FocusAction::Reset, None)).is_ok());

        app.settings.mcp.todo_write = true;
        app.todos.items = vec![TodoItem::new("原有待办")];
        let at = (Local::now() + chrono::Duration::days(1)).format("%Y-%m-%d %H:%M").to_string();
        let todo = || Request::AddTodo(TodoArgs {
            text: "发安装包".into(),
            remind_at: Some(at.clone()),
            request_id: Some("test-01".into()),
        });
        assert_eq!(app.handle_mcp(todo()).unwrap()["created"], true);
        assert_eq!(app.todos.items[0].text, "原有待办");
        app.todos = model::TodoList::load();
        assert_eq!(app.handle_mcp(todo()).unwrap()["created"], false);
        assert_eq!(app.todos.items.len(), 2);
        assert!(app.todos.items[1].reminder_due(&at));

        app.settings.save();
        assert_eq!(model::Settings::load().mcp, app.settings.mcp);
        fs::remove_file(directory.join("todo.txt")).unwrap();
        fs::remove_file(directory.join("settings.txt")).unwrap();
        let _ = fs::remove_dir(&directory);
        match previous {
            Some(previous) => std::env::set_var("ISLO_DATA_DIR", previous),
            None => std::env::remove_var("ISLO_DATA_DIR"),
        }
    }
}
