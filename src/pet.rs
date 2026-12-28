//! islo的原生矢量表情与连续形变。
//! Mouth vocabulary and expression mapping adapted from Aora Bot, Copyright (c) 2026 sam70361.
//! Aora Bot License 1.1: third_party/aora-bot/LICENSE; source and revision in NOTICE.
use crate::anim::{approach, lerp, smoothstep};
use crate::paint::{Card, H};
use crate::theme::{self, W};
use crate::pet_expressions::Expression;
use eframe::egui::Color32;

pub(crate) mod preview;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PetState {
    Awake,
    Curious,
    Waking,
    Happy,
    Satisfied,
    Music,
    Worried,
    Focused,
    Dozing,
    Sleeping,
    Listening,
    Thinking,
    Loading,
    Excited,
    Laughing,
    Shy,
    Sad,
    Angry,
    Surprised,
    Confused,
}

impl PetState {
    pub const ALL:[Self;20]=[Self::Awake,Self::Curious,Self::Waking,Self::Happy,Self::Satisfied,Self::Music,Self::Worried,Self::Focused,Self::Dozing,Self::Sleeping,Self::Listening,Self::Thinking,Self::Loading,Self::Excited,Self::Laughing,Self::Shy,Self::Sad,Self::Angry,Self::Surprised,Self::Confused];
    pub fn key(self)->&'static str {
        match self {Self::Awake=>"awake",Self::Curious=>"curious",Self::Waking=>"waking",Self::Happy=>"happy",Self::Satisfied=>"satisfied",Self::Music=>"music",Self::Worried=>"worried",Self::Focused=>"focused",Self::Dozing=>"dozing",Self::Sleeping=>"sleeping",Self::Listening=>"listening",Self::Thinking=>"thinking",Self::Loading=>"loading",Self::Excited=>"excited",Self::Laughing=>"laughing",Self::Shy=>"shy",Self::Sad=>"sad",Self::Angry=>"angry",Self::Surprised=>"surprised",Self::Confused=>"confused"}
    }
    pub fn parse(key:&str)->Option<Self> {Self::ALL.into_iter().find(|state|state.key()==key)}
    pub fn label(self,locale:crate::i18n::Locale)->&'static str {
        locale.text(match self {Self::Awake=>"待机",Self::Curious=>"好奇",Self::Waking=>"苏醒",Self::Happy=>"开心",Self::Satisfied=>"满足",Self::Music=>"听音乐",Self::Worried=>"担心",Self::Focused=>"专注",Self::Dozing=>"困倦",Self::Sleeping=>"睡眠",Self::Listening=>"倾听",Self::Thinking=>"思考",Self::Loading=>"加载",Self::Excited=>"兴奋",Self::Laughing=>"大笑",Self::Shy=>"害羞",Self::Sad=>"难过",Self::Angry=>"生气",Self::Surprised=>"惊讶",Self::Confused=>"疑惑"})
    }
}

#[derive(Clone,Copy,Debug)]
struct Mouth {width:f32,bend:f32,open:f32,wave:f32,skew:f32}
impl Mouth {
    // Aora Bot's line-face mouth units, fitted to islo's compact resident slot.
    fn target(state:PetState)->Self {
        let (width,bend,open,wave,skew)=match state {
            PetState::Happy|PetState::Satisfied=>(0.6,0.22,0.0,0.0,0.0),
            PetState::Excited=>(0.7,0.26,0.14,0.0,0.0),
            PetState::Laughing=>(0.5,0.14,0.62,0.0,0.0),
            PetState::Shy=>(0.5,0.15,0.0,0.0,0.7),
            PetState::Surprised=>(0.24,0.0,0.48,0.0,0.0),
            PetState::Focused|PetState::Curious=>(0.1,0.0,0.2,0.0,0.0),
            PetState::Confused|PetState::Worried=>(0.55,0.0,0.0,0.11,0.0),
            PetState::Sad|PetState::Angry=>(0.5,-0.18,0.0,0.0,0.0),
            PetState::Dozing=>(0.3,-0.1,0.0,0.0,0.0),
            PetState::Thinking|PetState::Loading=>(0.32,0.0,0.0,0.0,0.0),
            PetState::Listening|PetState::Sleeping=>(0.5,0.0,0.0,0.0,0.0),
            _=>(0.5,0.09,0.0,0.0,0.0),
        };
        Self {width:width*5.25,bend:bend*5.25,open:open*5.25,wave:wave*5.25,skew}
    }
    fn follow(&mut self,goal:Self,dt:f32) {
        self.width=approach(self.width,goal.width,14.0,dt);self.bend=approach(self.bend,goal.bend,14.0,dt);
        self.open=approach(self.open,goal.open,14.0,dt);self.wave=approach(self.wave,goal.wave,14.0,dt);self.skew=approach(self.skew,goal.skew,14.0,dt);
    }
    fn draw(self,c:&Card,cx:f32,y:f32) {
        let point=|u:f32,v:f32|(cx+u*self.width,y+self.bend*(1.0-u*u)+v*self.open/2.0+(u*std::f32::consts::TAU).sin()*self.wave+u*self.skew*0.5);
        let points:Vec<_>=if self.open>0.08 {(0..=32).map(|i|{let a=i as f32/32.0*std::f32::consts::TAU;point(a.cos(),a.sin())}).collect()}
            else {(0..=16).map(|i|point(i as f32/8.0-1.0,0.0)).collect()};
        c.path(&points,0.85,theme::WHITE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pointer_tracking_is_continuous_at_a_distance_and_keeps_fixed_expressions() {
        assert_eq!(pointer_gaze(0.0,0.0),[0.0;2]);
        assert!(pointer_gaze(500.0,500.0)[0]>pointer_gaze(100.0,100.0)[0],"远离小岛后仍应响应鼠标，而不是过早卡在边界");
        for state in [PetState::Awake,PetState::Laughing,PetState::Happy,PetState::Thinking,PetState::Music,PetState::Focused] {
            let mut pet=Pet::default();
            for _ in 0..120 {pet.step(state,0.0,1.0/60.0,pointer_gaze(1000.0,1000.0),true);}
            assert_eq!(pet.state,state,"跟随鼠标不能改变固定选择的表情");
            assert!(pet.gaze[0]>2.5 && pet.gaze[1]>1.3,"{state:?} 应有明显的水平和垂直注视：{:?}",pet.gaze);
            let right=pet.gaze;
            pet.step(state,0.0,1.0/60.0,pointer_gaze(-1000.0,-1000.0),true);
            assert!(pet.gaze[0]<right[0] && pet.gaze[0]>-2.5,"转向应平滑过渡，不能瞬间跳到另一侧");
            for _ in 0..120 {pet.step(state,0.0,1.0/60.0,pointer_gaze(-1000.0,-1000.0),true);}
            assert!(pet.gaze[0]< -2.5 && pet.gaze[1]< -1.3);
        }
        let mut pet=Pet::default();
        for _ in 0..120 {pet.step(PetState::Sleeping,0.0,1.0/60.0,pointer_gaze(1000.0,1000.0),true);}
        assert_eq!(pet.gaze,[0.0;2],"睡眠仍应保持闭眼姿态");
    }

    #[test]
    fn mouse_direction_changes_eye_shape_without_opening_closed_smile_eyes() {
        let mut pet=Pet::default();
        for _ in 0..120 {pet.step(PetState::Awake,0.0,1.0/60.0,pointer_gaze(1000.0,0.0),true);}
        assert!(pet.eyes[1].height-pet.eyes[0].height>0.8,"向右看时两只眼睛应产生可见的形态差异");
        for _ in 0..120 {pet.step(PetState::Laughing,0.0,1.0/60.0,pointer_gaze(1000.0,0.0),true);}
        assert!(pet.eyes.iter().all(|eye|eye.height<0.01 && eye.curve< -1.0),"大笑的弧形眼睛应保留");
        assert!(pet.eyes[0].tilt>0.35,"闭眼笑仍应随鼠标方向转动");
    }

    #[test]
    #[ignore="按需导出鼠标注视方向预览"]
    fn pointer_gaze_preview_gallery() {
        use eframe::egui::{self,Pos2,Rect,Vec2};
        let dest=std::path::PathBuf::from(std::env::var_os("ISLO_GAZE_PREVIEW_DIR").expect("需指定预览目录"));
        std::fs::create_dir_all(&dest).unwrap();
        let ctx=egui::Context::default();crate::theme::load_fonts(&ctx);
        let states=[PetState::Awake,PetState::Laughing,PetState::Music,PetState::Focused];
        let directions=[("Left",[-1200.0,0.0]),("Up",[0.0,-1200.0]),("Center",[0.0;2]),("Down",[0.0,1200.0]),("Right",[1200.0,0.0])];
        let mut raster=crate::preview_raster::Raster::new(800,560);
        for frame in 0..4 {
            let output=ctx.run(egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::new(800.0,560.0))),..Default::default()},|ctx|{
                egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx,|ui|{
                    ui.painter().rect_filled(ui.max_rect(),0.0,Color32::from_rgb(12,14,18));
                    ui.painter().text(Pos2::new(18.0,18.0),egui::Align2::LEFT_CENTER,"islo · mouse gaze",egui::FontId::proportional(18.0),theme::WHITE);
                    for (row,state) in states.into_iter().enumerate() {for (col,(label,offset)) in directions.into_iter().enumerate() {
                        let origin=Pos2::new(col as f32*160.0,row as f32*130.0+36.0);
                        let rect=Rect::from_min_size(origin,Vec2::new(160.0,130.0));
                        ui.painter().rect_filled(rect.shrink(4.0),10.0,Color32::from_rgb(23,26,32));
                        let mut pet=Pet::default();
                        for _ in 0..120 {pet.step(state,0.0,1.0/60.0,pointer_gaze(offset[0],offset[1]),true);}
                        let mut card=Card::new(ui,origin+Vec2::new(0.0,8.0),rect);card.s=3.0;pet.draw(&card,80.0/3.0,0.0,None);
                        ui.painter().text(origin+Vec2::new(80.0,113.0),egui::Align2::CENTER_CENTER,format!("{} · {label}",state.label(crate::i18n::Locale::En)),egui::FontId::proportional(11.0),theme::GRAY);
                    }}
                });
            });
            raster.update_textures(&output.textures_delta);
            if frame==3 {
                raster.buf.fill([0.0;4]);raster.draw(&ctx.tessellate(output.shapes,output.pixels_per_point),output.pixels_per_point);
                let mut rgba=Vec::new();raster.to_rgba8(&mut rgba);
                image::save_buffer(dest.join("mouse-gaze.png"),&rgba,800,560,image::ColorType::Rgba8).unwrap();
            }
            raster.free_textures(&output.textures_delta);
        }
    }

    #[test]
    #[ignore="按需导出 islo 全部表情的连续帧"]
    fn expression_preview_gallery() {
        use eframe::egui::{self,Pos2,Rect,Vec2};
        let dest=std::path::PathBuf::from(std::env::var_os("ISLO_PET_PREVIEW_DIR").expect("需指定预览目录"));
        std::fs::create_dir_all(&dest).unwrap();
        let old=std::env::var_os("ISLO_DATA_DIR");std::env::set_var("ISLO_DATA_DIR",dest.join("data"));
        let ctx=egui::Context::default();let _app=crate::app::App::new(&ctx,crate::app::Options{fetch_lyrics:false,pet_idle:1e9});
        let mut pets:Vec<_>=PetState::ALL.into_iter().map(|_|Pet::default()).collect();
        let mut raster=crate::preview_raster::Raster::new(800,480);
        for frame in 0..48 {
            let t=frame as f64/24.0;
            let out=ctx.run(egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::new(800.0,480.0))),time:Some(t),..Default::default()},|ctx|{
                egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx,|ui|{
                    ui.painter().rect_filled(ui.max_rect(),0.0,Color32::from_rgb(12,14,18));
                    ui.painter().text(Pos2::new(18.0,20.0),egui::Align2::LEFT_CENTER,"islo · 20 expressions",egui::FontId::proportional(18.0),theme::WHITE);
                    for (index,(pet,state)) in pets.iter_mut().zip(PetState::ALL).enumerate() {
                        let origin=Pos2::new((index%5)as f32*160.0,(index/5)as f32*110.0+40.0);
                        let rect=Rect::from_min_size(origin,Vec2::new(160.0,110.0));
                        ui.painter().rect_filled(rect.shrink(5.0),10.0,Color32::from_rgb(23,26,32));
                        pet.step(state,t,1.0/24.0,[0.0;2],true);
                        let mut c=Card::new(ui,origin+Vec2::new(0.0,12.0),rect);c.s=2.0;pet.draw(&c,40.0,t,None);
                        ui.painter().text(origin+Vec2::new(80.0,88.0),egui::Align2::CENTER_CENTER,state.label(crate::i18n::Locale::En),egui::FontId::proportional(12.0),Color32::from_gray(190));
                    }
                });
            });
            raster.update_textures(&out.textures_delta);raster.buf.fill([0.0,0.0,0.0,1.0]);
            raster.draw(&ctx.tessellate(out.shapes,out.pixels_per_point),out.pixels_per_point);
            let mut rgba=Vec::new();raster.to_rgba8(&mut rgba);
            image::save_buffer(dest.join(format!("frame-{frame:03}.png")),&rgba,800,480,image::ColorType::Rgba8).unwrap();
            if frame==47 {image::save_buffer(dest.join("expressions.png"),&rgba,800,480,image::ColorType::Rgba8).unwrap();}
            raster.free_textures(&out.textures_delta);
        }
        if let Some(old)=old {std::env::set_var("ISLO_DATA_DIR",old);}else{std::env::remove_var("ISLO_DATA_DIR");}
    }
    #[test]
    fn expression_changes_morph_and_hidden_previews_keep_their_playback_time() {
        let mut pet=Pet::default();pet.react(PetState::Laughing);
        pet.advance(10.0,false);assert_eq!(pet.reaction,Some((PetState::Laughing,2.6)));
        pet.step(PetState::Laughing,0.0,0.016,[0.0;2],true);
        assert!(pet.mouth.open>0.0 && pet.mouth.open<Mouth::target(PetState::Laughing).open,"嘴型应逐步过渡，不能瞬间跳变");
        for state in PetState::ALL {
            for frame in 0..90 {pet.step(state,frame as f64/60.0,1.0/60.0,[0.0;2],true);}
            assert!((pet.mouth.open-Mouth::target(state).open).abs()<0.01);
            assert!(!state.label(crate::i18n::Locale::En).chars().any(|c|('\u{4e00}'..='\u{9fff}').contains(&c)));
        }
        pet.advance(2.7,true);assert!(pet.reaction.is_none(),"预览结束后交回自动状态");
    }

    #[test]
    fn open_eyes_have_a_solid_center_at_fractional_scales() {
        use eframe::egui::{self,Pos2,Rect,Vec2};
        for scale in [1.0,1.25,1.5,1.75,2.0,2.25] {
            let ctx=egui::Context::default();
            let input=egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::splat(32.0))),
                viewports:std::iter::once((egui::ViewportId::ROOT,egui::ViewportInfo{native_pixels_per_point:Some(scale),..Default::default()})).collect(),..Default::default()};
            let output=ctx.run(input,|ctx|{egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx,|ui|{
                let c=Card::new(ui,Pos2::ZERO,ui.max_rect());
                Pet::default().draw_face(&c,16.0,None,Color32::WHITE);
            });});
            let mut raster=crate::preview_raster::Raster::new(80,80);
            raster.update_textures(&output.textures_delta);
            raster.draw(&ctx.tessellate(output.shapes,scale),scale);
            for x in [10.4,21.6] {
                let mut widths=Vec::new();
                for y in (12.5*scale) as usize..=(16.5*scale) as usize {
                    let alpha=raster.buf[y*raster.w+(x*scale) as usize][3];
                    assert!(alpha>0.95,"缩放 {scale} 眼睛中心在第 {y} 行透底，透明度 {alpha}");
                    let pixels=&raster.buf[y*raster.w+(x*scale) as usize-6..y*raster.w+(x*scale) as usize+7];
                    widths.push(pixels.iter().map(|p|p[3]).sum::<f32>());
                }
                let middle=widths[widths.len()/2];
                assert!(widths.iter().all(|w|w-middle<0.15),"缩放 {scale} 眼睛中段比圆头窄 {widths:?}");
            }
        }
    }

    #[test]
    fn living_pet_looks_in_the_pointer_direction_without_locking_in_a_corner() {
        assert_eq!(pointer_gaze(0.0,0.0),[0.0;2]);
        let right=pointer_gaze(640.0,80.0);
        let down=pointer_gaze(80.0,640.0);
        assert!(right[0]>down[0] && down[1]>right[1]);
        assert_eq!(pointer_gaze(-640.0,-80.0),right.map(|v|-v));
        let far=pointer_gaze(9000.0,-3000.0);
        assert!(far[0]<=4.5 && far[1]>=-2.5);
    }
    #[test]
    fn living_pet_leans_against_motion_then_settles_at_different_refresh_rates() {
        for hz in [20,60,144] {
            let mut pet=Pet::default();
            let dt=1.0/hz as f32;
            for _ in 0..hz/2 {pet.follow_drag(1.2,dt);}
            assert!(pet.lean.pos < -2.0);
            for _ in 0..hz/2 {pet.follow_drag(-1.2,dt);}
            assert!(pet.lean.pos > 2.0);
            for _ in 0..hz {pet.follow_drag(0.0,dt);}
            assert_eq!(pet.lean.pos,0.0);
        }
    }
    #[test]
    fn living_pet_props_respect_snapshots_sleep_and_existing_reactions() {
        let mut pet=Pet::default();
        pet.environment(false,[None,Some(85.0)],23);
        assert_eq!(pet.prop(),Some(Prop::Fan));
        pet.environment(false,[Some(82.0),None],23);
        assert_eq!(pet.prop(),Some(Prop::Fan));
        pet.environment(false,[Some(79.0),None],23);
        assert_eq!(pet.prop(),None);
        pet.state=PetState::Worried;
        pet.environment(true,[Some(86.0),None],23);
        assert_eq!(pet.prop(),Some(Prop::Battery));
        pet.environment(false,[None,None],23);
        assert_eq!(pet.prop(),None,"断网时不抱电池");
        pet.state=PetState::Awake;
        assert_eq!(pet.prop(),None,"停采后不保留风扇");
        pet.state=PetState::Dozing;
        assert_eq!(pet.prop(),Some(Prop::Blanket));
        pet.state=PetState::Sleeping;
        pet.environment(false,[None,None],5);
        assert_eq!(pet.prop(),Some(Prop::Blanket));
        pet.environment(false,[None,None],6);
        assert_eq!(pet.prop(),None);
        for state in [PetState::Happy,PetState::Satisfied,PetState::Focused,PetState::Waking] {
            pet.state=state;
            pet.environment(true,[Some(88.0),None],0);
            assert_eq!(pet.prop(),None);
        }
    }
    #[test]
    fn listening_uses_all_twelve_new_expressions_between_singing_poses(){
        let mut pet=Pet::default();let mut seen=std::collections::HashSet::new();
        for frame in 0..15000 {
            pet.step(PetState::Music,frame as f64/60.0,1.0/60.0,[0.0;2],true);
            if let Some(expression)=pet.expressions.current(){seen.insert(expression as usize);}
        }
        assert_eq!(seen.len(),12,"连续听歌应能轮换到十二组新表情");
    }
    #[test]
    fn listening_resumes_the_same_place_after_a_notice_or_pause(){
        let mut pet=Pet::default();
        for frame in 0..1080 {pet.step(PetState::Music,frame as f64/60.0,1.0/60.0,[0.0;2],true);}
        let expression=pet.expressions.current().expect("演唱一段后应穿插新表情");
        pet.step(PetState::Music,30.0,20.0,[0.0;2],false);
        assert_eq!(pet.expressions.current(),Some(expression),"展开面板应暂停轮换");
        for state in [PetState::Awake,PetState::Focused,PetState::Worried] {
            pet.step(state,31.0,1.0,[0.0;2],true);assert!(pet.expressions.current().is_none());
            pet.step(PetState::Music,42.0,0.0,[0.0;2],true);
            assert_eq!(pet.expressions.current(),Some(expression),"恢复听歌应从暂停处继续");
        }
        pet.react(PetState::Satisfied);pet.step(PetState::Satisfied,43.0,0.1,[0.0;2],true);
        assert_eq!(pet.expressions.current(),Some(crate::pet_expressions::Expression::Heart),"喝水反馈应保留优先级");
    }
    #[test]
    fn singing_keeps_each_expression_for_fifteen_seconds_after_the_transition() {
        let mut pet=Pet::default();
        pet.step(PetState::Music,0.0,0.0,[0.0;2],true);
        let pose=pet.music_pose();
        for frame in 1..960 {
            pet.step(PetState::Music,frame as f64/60.0,1.0/60.0,[0.0;2],true);
            assert_eq!(pet.music_pose(),pose,"一秒过渡和十五秒停留期间不能频繁换表情");
        }
        pet.step(PetState::Music,16.1,0.2,[0.0;2],true);
        assert_eq!(pet.expressions.current(),Some(Expression::Wink),"完整演唱一段后再穿插新表情");
        pet.step(PetState::Music,19.4,3.3,[0.0;2],true);
        assert_ne!(pet.music_pose(),pose);
    }
    #[test]
    fn singing_rotates_expressions_and_starts_with_the_microphone() {
        let mut pet=Pet::default();let mut poses=Vec::new();let mut eyes=Vec::new();
        let mut start=0.0;
        for expression in MUSIC_EXPRESSIONS.into_iter().take(7) {
            pet.music_age=start;
            for frame in 0..60 {pet.step(PetState::Music,frame as f64/60.0,1.0/60.0,[0.0;2],true);}
            poses.push(pet.music_pose());eyes.push(pet.eyes.map(|eye|(eye.height,eye.curve)));
            start+=MUSIC_PERIOD+expression.duration();
        }
        assert_eq!(poses,vec![MusicPose::Microphone,MusicPose::Hum,MusicPose::SideSing,MusicPose::Squint,MusicPose::HighNote,MusicPose::Smile,MusicPose::Microphone]);
        assert_ne!(eyes[0],eyes[2]);assert_ne!(eyes[2],eyes[3]);assert_ne!(eyes[3],eyes[4]);
        let age=pet.age;
        let music_age=pet.music_age;
        pet.step(PetState::Music,100.0,20.0,[0.0;2],false);
        assert_eq!(pet.age,age,"展开面板时不应跳过演唱表情");
        assert_eq!(pet.music_age,music_age);
        pet.step(PetState::Awake,101.0,0.1,[0.0;2],true);
        pet.step(PetState::Music,102.0,0.1,[0.0;2],true);
        assert!((pet.music_age-music_age-0.1).abs()<0.001,"恢复听歌后继续轮换");
    }
    #[test]
    fn microphone_moves_gently_while_the_head_keeps_facing_the_mouth() {
        let mut heights=Vec::new();let mut angles=Vec::new();
        for frame in 0..600 {
            let (head,angle)=microphone_pose(frame as f32/60.0);
            let tip=[head[0]+7.0*angle.cos(),head[1]+7.0*angle.sin()];
            let distance=|p:[f32;2]|((p[0]+0.8).powi(2)+(p[1]-20.7).powi(2)).sqrt();
            assert!(distance(head)<distance(tip),"麦头应在嘴边，麦柄朝外");
            assert!(head[0]-2.6>1.4 && head[1]-2.6>17.0,"不能遮住嘴或眼睛");
            assert!(tip[0]+1.0<16.0 && tip[1]+1.0<28.0,"摆动不能超出常驻槽位");
            heights.push(head[1]);angles.push(angle);
        }
        let range=|values:Vec<f32>|values.iter().copied().fold(f32::NEG_INFINITY,f32::max)-values.iter().copied().fold(f32::INFINITY,f32::min);
        assert!((0.6..1.1).contains(&range(heights)),"麦头应有细微起伏");
        assert!((0.10..0.18).contains(&range(angles)),"麦柄应有轻微转动");
    }
    #[test]
    #[ignore="按需导出听歌状态的实际界面动图"]
    fn listening_expression_gallery(){
        use eframe::egui::{self,Pos2,Rect,Vec2};
        use crate::app::{App,Env,Options,WIN_W,WIN_H};
        let dest=std::path::PathBuf::from(std::env::var_os("ISLO_LISTENING_PREVIEW").expect("需指定预览目录"));
        std::fs::create_dir_all(&dest).unwrap();
        std::env::set_var("ISLO_DATA_DIR",std::env::temp_dir().join(format!("daozai-listening-{}",std::process::id())));
        let ctx=egui::Context::default();let mut app=App::new(&ctx,Options{fetch_lyrics:false,pet_idle:1e9});
        app.settings.pet=true;app.settings.minimal=false;app.settings.island_lyrics=false;
        let mut scenes=Vec::new();let mut start=0.0;
        for (index,expression) in MUSIC_EXPRESSIONS.into_iter().enumerate() {
            if [0,2].contains(&index) {scenes.push((format!("演唱动作 {}",index+1),start));}
            if [0,1,3,4,5,11].contains(&index) {
                let name=match expression {Expression::Wink=>"调皮眨眼",Expression::Delighted=>"偷偷开心",Expression::Blush=>"害羞脸红",
                    Expression::Heart=>"悄悄比心",Expression::Scan=>"慢慢巡视",_=>"左右张望"};
                scenes.push((name.to_owned(),start+MUSIC_PERIOD));
            }
            start+=MUSIC_PERIOD+expression.duration();
        }
        let mut raster=crate::preview_raster::Raster::new(1280,540);let mut sequence=0;
        for (index,(_,at)) in scenes.iter().enumerate() {
            app.pet.music_age=*at;
            for frame in 0..32 {
                let t=sequence as f64/10.0;sequence+=1;
                let env=Env{t,clock:"09:41:00".into(),today:"2026-11-07".into(),date:"11月7日 周六".into(),idle_seconds:Some(0.0),
                    media:crate::smtc::NowPlaying{title:"晚风与星光".into(),artist:"示例歌手".into(),playing:true,duration:240.0,..Default::default()},..Default::default()};
                let input=egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::new(WIN_W,WIN_H))),time:Some(t),
                    viewports:std::iter::once((egui::ViewportId::ROOT,egui::ViewportInfo{native_pixels_per_point:Some(2.0),..Default::default()})).collect(),..Default::default()};
                let output=ctx.run(input,|ctx|{egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx,|ui|{app.frame(ui,ui.max_rect(),&env);});});
                raster.update_textures(&output.textures_delta);raster.buf.fill([0.95,0.96,0.98,1.0]);
                raster.draw(&ctx.tessellate(output.shapes,output.pixels_per_point),output.pixels_per_point);
                let mut rgba=Vec::new();raster.to_rgba8(&mut rgba);let image=image::RgbaImage::from_raw(1280,540,rgba).unwrap();
                image::imageops::crop_imm(&image,420,0,440,100).to_image().save(dest.join(format!("music-{index:02}-{frame:03}.png"))).unwrap();
                raster.free_textures(&output.textures_delta);
            }
        }
        std::fs::write(dest.join("scenes.json"),serde_json::to_string(&scenes).unwrap()).unwrap();
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MusicPose { Microphone, Hum, SideSing, Squint, HighNote, Smile }

const MUSIC_PERIOD:f32=16.0;
const MUSIC_EXPRESSIONS:[Expression;12]=[
    Expression::Wink,Expression::Delighted,Expression::Smug,Expression::Blush,
    Expression::Heart,Expression::Scan,Expression::SideGlance,Expression::Giggle,
    Expression::Praised,Expression::Peek,Expression::ShyPeek,Expression::Search,
];
struct MusicSegment {
    pose:MusicPose,
    elapsed:f32,
    expression:Option<(Expression,f32)>,
}
fn music_segment_at(age:f32)->MusicSegment {
    let cycle=MUSIC_EXPRESSIONS.iter().map(|expression|MUSIC_PERIOD+expression.duration()).sum::<f32>();
    let mut time=age%cycle;
    for (index,expression) in MUSIC_EXPRESSIONS.into_iter().enumerate() {
        let pose=match index%6 {0=>MusicPose::Microphone,1=>MusicPose::Hum,2=>MusicPose::SideSing,3=>MusicPose::Squint,4=>MusicPose::HighNote,_=>MusicPose::Smile};
        if time<MUSIC_PERIOD {return MusicSegment{pose,elapsed:time,expression:None};}
        time-=MUSIC_PERIOD;
        if time<expression.duration(){return MusicSegment{pose,elapsed:MUSIC_PERIOD,expression:Some((expression,time))};}
        time-=expression.duration();
    }
    MusicSegment{pose:MusicPose::Microphone,elapsed:0.0,expression:None}
}

fn microphone_pose(age:f32)->([f32;2],f32) {
    ([5.9+(age*0.95).sin()*0.2,20.8+(age*1.35).sin()*0.45],35.0_f32.to_radians()+(age*1.1).sin()*0.07)
}

/// 两轴共用距离，指针走远时仍可分辨方向，靠近眼睛时平滑回正。
pub(crate) fn pointer_gaze(dx:f32,dy:f32)->[f32;2] {
    [dx/(dx.abs()+80.0),dy/(dy.abs()+75.0)]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Prop { Battery, Fan, Blanket }

fn battery(c:&Card,cx:f32,t:f32) {
    let y=19.8+0.35*(t*2.2).sin();
    c.fill(cx-8.0,y,15.5,7.5,2.0,theme::BTN);
    c.stroke(cx-8.0,y,15.5,7.5,2.0,1.1,theme::RED_TOP);
    c.fill(cx+8.2,y+2.2,1.7,3.1,0.8,theme::RED_TOP);
    c.fill(cx-6.2,y+1.6,3.2,4.3,0.8,theme::RED_TOP);
    for x in [-9.6,6.0] {c.fill(cx+x,y+0.3,4.0,3.6,1.8,theme::WHITE);}
}

fn fan(c:&Card,cx:f32,t:f32) {
    let x=cx+13.2;
    let y=16.8+0.5*(t*2.0).sin();
    let mint=Color32::from_rgb(103,233,208);
    c.fill(x-1.2,y+4.8,2.4,6.0,1.2,mint);
    c.fill(x-2.6,y+6.6,4.3,3.1,1.5,theme::WHITE);
    c.ring(x,y,5.2,1.0,mint);
    for blade in 0..3 {
        let (dy,dx)=(t*7.5+blade as f32*std::f32::consts::TAU/3.0).sin_cos();
        c.circle(x+dx*2.7,y+dy*2.7,1.65,mint);
    }
    c.circle(x,y,1.0,theme::WHITE);
    crate::paint::droplet(c,cx-13.5,9.0+0.7*(t*3.0).sin(),2.8,theme::CYAN);
}

fn blanket(c:&Card,cx:f32,t:f32) {
    let y=19.7+0.55*(t*1.2).sin();
    let lilac=Color32::from_rgb(187,175,255);
    c.fill(cx-13.5,y,27.0,27.5-y,3.5,Color32::from_rgb(113,100,208));
    c.fill(cx-13.5,y,27.0,2.8,1.4,lilac);
    for x in [-7.5,0.0,7.5] {c.circle(cx+x,24.8,0.85,lilac);}
    for x in [-9.0,5.0] {c.fill(cx+x,y-0.9,4.0,3.2,1.6,theme::WHITE);}
}

fn headphones(c:&Card,cx:f32,y:f32) {
    let blue=Color32::from_rgb(125,193,255);
    let arch=[(-12.7,14.2),(-12.2,10.8),(-10.4,7.8),(-7.4,5.6),(-4.0,4.5),(0.0,4.1),
        (4.0,4.5),(7.4,5.6),(10.4,7.8),(12.2,10.8),(12.7,14.2)];
    c.path(&arch.map(|(x,v)|(cx+x,y+v)),1.6,blue);
    for side in [-1.0,1.0] {
        let x=cx+side*12.4;
        c.fill(x-2.2,y+11.8,4.4,7.8,2.2,blue);
        c.fill(x+side*1.8-0.85,y+13.3,1.7,4.8,0.8,theme::WHITE);
    }
}

fn microphone(c:&Card,cx:f32,y:f32,age:f32){
    let age=if crate::bar_layout::animations_enabled(){age}else{0.0};
    let (head,angle)=microphone_pose(age);
    let point=|s:f32,v:f32|(cx+head[0]+s*angle.cos()-v*angle.sin(),y+head[1]+s*angle.sin()+v*angle.cos());
    let capsule=|start:f32,end:f32,width:f32,color:Color32|{
        let a=point(start,0.0);let b=point(end,0.0);
        c.seg(a,b,width,color);c.circle(a.0,a.1,width/2.0,color);c.circle(b.0,b.1,width/2.0,color);
    };
    let line=|a:(f32,f32),b:(f32,f32),width:f32,color:Color32|c.seg(point(a.0,a.1),point(b.0,b.1),width,color);
    capsule(2.3,7.0,1.9,Color32::from_rgb(176,183,197));
    capsule(2.5,6.8,1.45,Color32::from_rgb(76,84,101));
    line((3.4,-0.53),(6.4,-0.53),0.28,Color32::from_rgb(218,225,237));
    capsule(2.05,2.65,2.6,Color32::from_rgb(126,137,157));
    let head=point(0.0,0.0);
    c.circle(head.0,head.1,2.6,Color32::from_rgb(222,228,238));
    c.circle(head.0,head.1,2.15,Color32::from_rgb(164,176,194));
    for s in [-1.0f32,0.0,1.0] {let v=(4.0-s*s).sqrt()*0.88;line((s,-v),(s,v),0.32,Color32::from_rgb(92,105,126));}
    for v in [-1.0f32,0.0,1.0] {let s=(4.0-v*v).sqrt()*0.88;line((-s,v),(s,v),0.3,Color32::from_rgb(226,232,243));}
}

#[derive(Clone, Copy)]
struct Eye {
    height: f32,
    spread: f32,
    curve: f32,
    y: f32,
    tilt: f32,
}

impl Eye {
    fn open(height: f32) -> Self { Self { height, spread: 0.0, curve: 0.0, y: 0.0, tilt: 0.0 } }
    fn arc(spread: f32, curve: f32) -> Self { Self { spread, curve, ..Self::open(0.0) } }
    fn follow(&mut self, goal: Self, dt: f32) {
        self.height = approach(self.height, goal.height, 17.0, dt);
        self.spread = approach(self.spread, goal.spread, 17.0, dt);
        self.curve = approach(self.curve, goal.curve, 17.0, dt);
        self.y = approach(self.y, goal.y, 12.0, dt);
        self.tilt = approach(self.tilt, goal.tilt, 12.0, dt);
    }
}

pub(crate) struct Pet {
    pub state: PetState,
    pub preview: PetState,
    pub reaction: Option<(PetState, f32)>,
    pub waking_until: f64,
    pub last_idle: f64,
    pub hovered: bool,
    pub worried: bool,
    low_battery: bool,
    hot: bool,
    night: bool,
    lean: crate::anim::Spring,
    pub expressions: crate::pet_expressions::Expressions,
    pub(crate) fixed_expression: bool,
    #[cfg(feature="sdk-js")]
    body: Option<std::sync::Arc<crate::sdk_spike::local::pet_body::Body>>,
    #[cfg(feature="sdk-js")]
    body_player: crate::sdk_spike::local::pet_body::Player,
    age: f32,
    music_age:f32,
    eyes: [Eye; 2],
    gaze: [f32; 2],
    y: f32,
    mouth:Mouth,
    blush:f32,
}

impl Default for Pet {
    fn default() -> Self {
        Self { state: PetState::Awake, preview:PetState::Happy, reaction: None, waking_until: 0.0, last_idle: 0.0,
            hovered: false, worried: false, expressions:Default::default(), fixed_expression:false, age: 0.0, music_age:0.0, eyes: [Eye::open(4.4); 2], gaze: [0.0; 2], y: 0.0, mouth:Mouth::target(PetState::Awake),blush:0.0,
            low_battery:false, hot:false, night:false, lean:crate::anim::Spring::new(0.0,320.0,0.55),
            #[cfg(feature="sdk-js")]
            body: None,
            #[cfg(feature="sdk-js")]
            body_player: Default::default(),
        }
    }
}

impl Pet {
    pub fn environment(&mut self,low_battery:bool,temperatures:[Option<f32>;2],hour:usize) {
        self.low_battery=low_battery;
        // 沿用性能页高温色的阈值，降温后留出 5℃ 回差，避免反复收放。
        let threshold=if self.hot {80.0}else{85.0};
        self.hot=temperatures.into_iter().flatten().any(|t|t.is_finite() && t>=threshold);
        self.night=!(6..23).contains(&hour);
    }

    fn prop(&self)->Option<Prop> {
        match self.state {
            PetState::Worried if self.low_battery=>Some(Prop::Battery),
            PetState::Awake | PetState::Curious if self.hot=>Some(Prop::Fan),
            PetState::Dozing | PetState::Sleeping if self.night=>Some(Prop::Blanket),
            _=>None,
        }
    }

    pub fn follow_drag(&mut self,speed:f32,dt:f32) {
        if speed==0.0 && self.lean.pos==0.0 && self.lean.vel==0.0 {return;}
        self.lean.target=(-speed*3.5).clamp(-3.5,3.5);
        self.lean.step(dt);
        if speed==0.0 && self.lean.settled(3.5) {self.lean.snap(0.0);}
    }

    #[cfg(feature="sdk-js")]
    pub(crate) fn set_body(&mut self, body: Option<std::sync::Arc<crate::sdk_spike::local::pet_body::Body>>) {
        match (&self.body, &body) {
            (None, None) => return,
            (Some(previous), Some(next)) if std::sync::Arc::ptr_eq(previous, next) => return,
            _ => {}
        }
        if body.is_some() { self.age = 0.0; }
        self.body = body;
        self.body_player = Default::default();
    }

    #[cfg(feature="sdk-js")]
    pub(crate) fn body_frame_delay(&self) -> Option<std::time::Duration> {
        if !crate::bar_layout::animations_enabled() { return None; }
        self.body.as_ref()?.frame_delay(self.state, self.age)
    }

    pub fn react(&mut self, state: PetState) { self.reaction = Some((state, self.expressions.react(state))); self.age = 0.0; }
    /// 反馈只在实际可见时计时，避免用户还在面板里操作时就播完。
    pub fn advance(&mut self, dt: f32, visible: bool) {
        if visible {
            if let Some((_, remaining)) = &mut self.reaction {
                *remaining -= dt;
                if *remaining <= 0.0 { self.reaction = None; }
            }
        }
    }
    pub fn music_pose(&self)->MusicPose {
        music_segment_at(self.music_age).pose
    }

    pub fn step(&mut self, state: PetState, t: f64, dt: f32, gaze: [f32; 2], visible: bool) {
        if self.state==PetState::Music && matches!(state,PetState::Awake|PetState::Curious) {self.expressions.clear();}
        if self.fixed_expression {self.expressions.clear();} else {self.expressions.step(state,dt,visible);}
        if state != self.state { self.state = state; self.age = 0.0; }
        if visible { self.age += dt; }
        if state==PetState::Music && visible {
            self.music_age+=dt;
            if !self.fixed_expression {
                if let Some((expression,time))=music_segment_at(self.music_age).expression {self.expressions.play_at(expression,time);}
            }
        }
        let age = self.age;
        let mut eyes = [Eye::open(4.4); 2];
        let mut y = (t as f32 * 1.7).sin() * 0.35;
        let mut look = [0.0;2];
        match state {
            PetState::Awake => {},
            PetState::Curious => {
                eyes[0].height = 5.6; eyes[1].height = 6.3;
                eyes[0].y = 0.6; eyes[1].y = -0.6;
            },
            PetState::Waking => {
                eyes[0].height = lerp(0.0, 4.4, smoothstep(0.1, 0.65, age));
                eyes[1].height = lerp(0.0, 4.4, smoothstep(0.4, 1.1, age));
                y = 1.0 - smoothstep(0.0, 1.2, age); look = [0.0; 2];
            },
            PetState::Happy => {
                eyes = [Eye::arc(2.6, -1.8); 2];
                y = -(age * 7.5).sin().abs() * 2.0 * (-age * 0.65).exp();
            },
            PetState::Satisfied => {
                eyes = [Eye::arc(2.2, -1.2); 2];
                y = (age * 8.0).sin() * 1.2 * (-age * 0.8).exp();
            },
            PetState::Music => {
                let age=self.music_age;
                let sway=(age*1.4).sin();
                look=[0.0,0.0];y=-0.5+sway*0.25;
                match self.music_pose() {
                    MusicPose::Microphone=>{eyes=[Eye::arc(2.5,0.7);2];},
                    MusicPose::SideSing=>{eyes=[Eye::open(1.6);2];eyes[0].y=-0.5;eyes[1].y=0.5;look=[0.4,0.0];y=sway*0.35;},
                    MusicPose::HighNote=>{eyes=[Eye::arc(2.3,-0.7);2];eyes[0].tilt=-0.3;eyes[1].tilt=0.3;y=-1.5+sway*0.2;},
                    MusicPose::Hum=>{eyes=[Eye::arc(2.5,0.7);2];y=sway*0.3;},
                    MusicPose::Squint=>{eyes=[Eye::arc(1.6,0.0);2];y=sway*0.45;},
                    MusicPose::Smile=>{eyes=[Eye::arc(2.3,-0.8);2];eyes[0].y=-0.5;eyes[1].y=0.5;look=[sway*0.5,0.0];},
                }
            },
            PetState::Worried => {
                eyes[0] = Eye { spread: -0.6, tilt: -0.7, y: 0.4, ..Eye::open(2.8) };
                eyes[1] = Eye { spread: 0.6, tilt: 0.7, y: 1.0, ..Eye::open(1.8) };
            },
            PetState::Focused => { eyes = [Eye::open(1.8); 2]; y = 0.0; },
            PetState::Dozing => { eyes = [Eye::open(0.6); 2]; y = 1.0; look = [0.0; 2]; },
            PetState::Sleeping => { eyes = [Eye::arc(2.4, 1.0); 2]; y = 0.8 + (t as f32 * 1.2).sin() * 0.4; look = [0.0; 2]; },
            PetState::Listening=>{eyes=[Eye::open(5.0);2];eyes[1].y=-0.4;},
            PetState::Thinking=>{eyes[0]=Eye::open(1.8);eyes[1]=Eye::open(4.6);look=[1.0,-0.7];y=0.0;},
            PetState::Loading=>{eyes=[Eye::open(3.8);2];look=[(age*1.2).sin()*0.7,0.0];y=0.0;},
            PetState::Excited=>{eyes=[Eye::open(6.2);2];y=-(age*5.0).sin().abs()*1.2;look=[0.0;2];},
            PetState::Laughing=>{eyes=[Eye::arc(2.8,-1.8);2];y=(age*8.0).sin()*0.6;look=[0.0;2];},
            PetState::Shy=>{eyes=[Eye::arc(2.0,0.8);2];look=[0.5,0.7];y=0.4;},
            PetState::Sad=>{eyes=[Eye::open(2.5);2];eyes[0].tilt=0.7;eyes[1].tilt=-0.7;y=0.8;look=[0.0,0.4];},
            PetState::Angry=>{eyes=[Eye::open(2.8);2];eyes[0].tilt=-0.7;eyes[1].tilt=0.7;y=-0.3;look=[0.0;2];},
            PetState::Surprised=>{eyes=[Eye::open(6.8);2];look=[0.0;2];y=-0.4;},
            PetState::Confused=>{eyes[0]=Eye::open(5.8);eyes[1]=Eye::open(2.6);eyes[1].y=0.5;look=[-0.5,0.0];},
        }
        let tracking=match state {PetState::Sleeping|PetState::Dozing=>0.0,PetState::Waking=>smoothstep(0.4,1.2,age),PetState::Focused=>0.55,PetState::Music=>0.7,_=>1.0};
        let horizontal=gaze[0].clamp(-1.0,1.0)*tracking;
        let vertical=gaze[1].clamp(-1.0,1.0)*tracking;
        look[0]=(look[0]+horizontal*5.6).clamp(-6.0,6.0);
        look[1]=(look[1]+vertical*2.8).clamp(-3.2,3.2);
        for (index,eye) in eyes.iter_mut().enumerate() {
            let side=if index==0{-1.0}else{1.0};
            eye.height*=1.0+side*horizontal*0.14-vertical*0.1;
            eye.tilt+=horizontal*0.45;
        }
        if self.expressions.current().is_some() {
            eyes=[Eye::open(4.4);2];y=0.0;
            if !matches!(state,PetState::Awake|PetState::Curious) {look=[0.0;2];}
        } else {
            match self.prop() {
                Some(Prop::Battery)=>{look=[gaze[0]*0.45,0.25];y=-1.0;},
                Some(Prop::Fan)=>{look=[-2.4+gaze[0]*0.4,gaze[1]*0.55];eyes[1].height*=0.55;},
                _=>{},
            }
        }
        if self.expressions.current().is_none() && matches!(state, PetState::Awake | PetState::Curious | PetState::Focused | PetState::Worried) {
            let start = 2.0 + crate::anim::hash01((t / 5.6).floor() as u64) * 2.7;
            let blink = ((t % 5.6) as f32 - start) / 0.18;
            if (0.0..1.0).contains(&blink) {
                for eye in &mut eyes { eye.height *= 1.0 - (blink * std::f32::consts::PI).sin(); }
            }
        }
        let eye_dt=if state==PetState::Music {dt*0.2}else{dt};
        for (eye, goal) in self.eyes.iter_mut().zip(eyes) { eye.follow(goal, eye_dt); }
        for (axis, goal) in self.gaze.iter_mut().zip(look) { *axis = approach(*axis, goal, 15.0, dt); }
        self.y = approach(self.y, y, 14.0, dt);
        self.mouth.follow(Mouth::target(state),dt);
        self.blush=approach(self.blush,if matches!(state,PetState::Happy|PetState::Satisfied|PetState::Excited|PetState::Laughing|PetState::Shy){1.0}else{0.0},12.0,dt);
    }

    fn draw_face(&mut self, c: &Card, cx: f32, palette:Option<crate::skin_paint::Palette>, ink:Color32) -> bool {
        if self.expressions.current().is_some() {
            let dx=if matches!(self.state,PetState::Awake|PetState::Curious){self.gaze[0]*0.55}else{0.0};
            return self.expressions.draw(c,cx+dx,palette);
        }
        for (i, eye) in self.eyes.iter().enumerate() {
            let x = cx + if i == 0 { -5.6 } else { 5.6 } + self.gaze[0];
            let y = 14.5 + self.y + eye.y + self.gaze[1];
            let stroke=if self.state==PetState::Music {3.6-0.8*smoothstep(0.5,1.5,eye.spread.abs())}else{3.6};
            if eye.spread.abs()<0.01 && eye.curve.abs()<0.01 {
                // 直眼一次填满，避免圆头与线段在两端重复叠色，显得中间变细。
                let h=stroke+(eye.height+2.0*eye.tilt).abs();
                let rect=c.rect(x-stroke*0.5,y-h*0.5,stroke,h);
                c.painter.add(eframe::egui::epaint::RectShape::filled(rect,u8::MAX,ink).with_round_to_pixels(false));
                continue;
            }
            let points: [_;13] = std::array::from_fn(|n| {
                let q = n as f32 / 6.0 - 1.0;
                (x + q * eye.spread, y + q * (eye.height / 2.0 + eye.tilt) + (1.0 - q*q) * eye.curve)
            });
            c.path(&points, stroke, ink);
            // 圆端点保持胶囊眼睛的轮廓。
            for p in [points[0], points[12]] { c.circle(p.0, p.1, stroke/2.0, ink); }
        }
        if self.state!=PetState::Music {self.mouth.draw(c,cx+self.gaze[0]*0.5,22.0+self.y+self.gaze[1]*0.75);}
        if self.blush>0.01 {for x in [cx-10.5,cx+10.5]{c.fill(x-1.6,18.6+self.y,3.2,1.4,0.7,theme::RED_TOP.gamma_multiply(self.blush*0.6));}}
        false
    }

    #[cfg(feature="sdk-js")]
    pub(crate) fn draw_canvas_face(&mut self,c:&Card,cx:f32,palette:Option<crate::skin_paint::Palette>,ink:Color32) {
        self.draw_face(c,cx,palette,ink);
    }

    pub fn draw(&mut self, c: &Card, cx: f32, t: f64, palette:Option<crate::skin_paint::Palette>) {
        let cx=cx+self.lean.pos.clamp(-3.5,3.5);
        #[cfg(feature="sdk-js")]
        if let Some(body) = &self.body {
            let age = if crate::bar_layout::animations_enabled() { self.age } else { 0.0 };
            if self.body_player.draw(body, &c.painter, c.rect(cx-24.0,0.0,48.0,30.0), self.state, age) {
                return;
            }
        }
        let animate=crate::bar_layout::animations_enabled();
        let bob=(animate && self.state==PetState::Music).then(||c.shifted(0.0,(self.music_age*10.0).sin()*0.72));
        let c=bob.as_ref().unwrap_or(c);
        if self.draw_face(c,cx,palette,theme::WHITE) {return;}
        let t=if animate {t as f32}else{0.0};
        match self.prop() {
            Some(Prop::Battery)=>battery(c,cx,t),
            Some(Prop::Fan)=>fan(c,cx,t),
            Some(Prop::Blanket)=>blanket(c,cx,t),
            None=>{},
        }
        match self.state {
            PetState::Dozing | PetState::Sleeping => {
                let bob = ((t * 1.4).sin() + 1.0) * 0.7;
                c.text(cx+14.0, 13.0-bob, "z", 7.0, W::Bold, Color32::from_rgb(170,160,255), H::Left);
                if self.state == PetState::Sleeping { c.text(cx+19.0, 9.0-bob, "z", 5.5, W::Bold, Color32::from_rgb(170,160,255), H::Left); }
            },
            PetState::Happy => {
                let k = smoothstep(0.0, 0.2, self.age) * (1.0-smoothstep(1.5, 2.5, self.age));
                let c = c.faded(k);
                for (dx, y, r) in [(-18.0, 9.0, 2.1), (18.0, 8.0, 2.8)] {
                    c.seg((cx+dx-r,y),(cx+dx+r,y),1.0,theme::GREEN);
                    c.seg((cx+dx,y-r),(cx+dx,y+r),1.0,theme::GREEN);
                }
            },
            PetState::Satisfied => crate::paint::droplet(c,cx+18.0,12.0,5.0,theme::CYAN),
            PetState::Music => {
                let segment=music_segment_at(self.music_age);
                self.draw_music(&c.faded(smoothstep(0.0,1.0,segment.elapsed)),cx,segment.pose);
            },
            PetState::Worried if !self.low_battery => {
                c.fill(cx+17.0,8.0,1.6,4.2,0.8,theme::YELLOW);
                c.circle(cx+17.8,14.5,0.9,theme::YELLOW);
            },
            PetState::Thinking|PetState::Loading=>{
                for i in 0..3 {let phase=(self.age*2.0-i as f32*0.7).sin()*0.5+0.5;c.circle(cx+13.0+i as f32*3.0,8.0,0.7+phase*0.25,theme::CYAN.gamma_multiply(0.3+phase*0.7));}
            },
            PetState::Excited=>{for (x,y) in [(cx-17.0,8.0),(cx+17.0,7.0)]{c.seg((x-1.7,y),(x+1.7,y),0.8,theme::YELLOW);c.seg((x,y-1.7),(x,y+1.7),0.8,theme::YELLOW);}},
            PetState::Sad=>crate::paint::droplet(c,cx+12.0,18.0+self.y,3.0,theme::CYAN),
            PetState::Angry=>{for side in [-1.0,1.0]{let x=cx+side*5.6;c.seg((x-2.2,8.0+self.y-side*0.7),(x+2.2,8.0+self.y+side*0.7),1.0,theme::WHITE);}},
            PetState::Surprised=>{c.seg((cx+15.0,7.0),(cx+16.5,5.0),0.9,theme::YELLOW);c.seg((cx+17.0,10.0),(cx+19.0,9.6),0.9,theme::YELLOW);},
            PetState::Confused=>{c.text(cx+14.0,10.0,"?",8.0,W::Semibold,theme::CYAN,H::Left);},
            _ => {},
        }
    }

    fn draw_music(&self,c:&Card,cx:f32,pose:MusicPose){
        let y=self.y+self.gaze[1];
        headphones(c,cx,y);
        let pulse=(self.music_age*2.0).sin()*0.5+0.5;
        let mouth=|rx:f32,ry:f32|{
            let points:[_;25]=std::array::from_fn(|n|{let angle=n as f32/24.0*std::f32::consts::TAU;(cx-0.8+angle.cos()*rx,20.7+y+angle.sin()*ry)});
            c.path(&points,0.9,theme::WHITE);
        };
        match pose {
            MusicPose::Microphone=>mouth(1.1,0.8+pulse*0.5),
            MusicPose::SideSing=>mouth(1.5,0.8+pulse*0.3),
            MusicPose::HighNote=>mouth(1.7,1.6+pulse*0.5),
            MusicPose::Hum=>c.path(&[(cx-2.7,20.7+y),(cx-1.8,21.4+y),(cx-0.8,21.0+y),(cx+0.2,21.4+y),(cx+1.1,20.7+y)],0.9,theme::WHITE),
            MusicPose::Squint=>mouth(1.2,0.4+pulse*0.6),
            MusicPose::Smile=>c.path(&[(cx-2.5,20.6+y),(cx-1.6,21.6+y),(cx-0.5,21.9+y),(cx+0.6,21.6+y),(cx+1.5,20.6+y)],1.0,theme::WHITE),
        }
        if matches!(pose,MusicPose::Microphone|MusicPose::SideSing|MusicPose::HighNote) {
            microphone(c,cx,y,self.music_age);
        } else {
            let y=7.5+(self.music_age*1.4).sin()*0.6;
            c.seg((cx+18.0,y-3.0),(cx+18.0,y+3.0),1.1,theme::WHITE);
            c.seg((cx+18.0,y-3.0),(cx+20.0,y-2.0),1.1,theme::WHITE);
            c.circle(cx+16.8,y+3.0,1.5,theme::WHITE);
        }
    }
}
