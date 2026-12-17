use crate::{orbit_settings::{self,Order,Entry},layered::Frame,render::{premul,over},shell,win::*};
use std::{cell::RefCell,path::{Path,PathBuf},collections::BTreeMap,fs,io,os::windows::fs::MetadataExt};
use windows::{Win32::{Foundation::*,Graphics::Gdi::*,System::Threading::GetCurrentProcessId,UI::{WindowsAndMessaging::*,Input::KeyboardAndMouse::VK_ESCAPE}},core::*};

const CLASS: PCWSTR=w!("RedMonkey.DesktopOrbit.Surface");
pub const TIMER:usize=39;
const GROUPS:[&str;4]=["应用","项目","媒体","文件"];
const VISIBLE_ITEMS:usize=8;
const WM_ORBIT_SCROLL:u32=WM_APP+43;
static GUARD:std::sync::atomic::AtomicBool=std::sync::atomic::AtomicBool::new(false);
const OPEN_RATE:f32=32.;
const CLOSE_RATE:f32=40.;
const INK:u32=0xF0EFEB;

const INNER:i32=143;
const OUTER:i32=306;
const PALETTE:[u32;4]=[0xB6A583,0xCCA9B1,0xABD7A3,0x8DBFE4];

#[derive(Clone)]
struct Item{path:PathBuf,name:String,icon:i32,g:usize}
#[derive(Clone)]
enum Action{Group(usize),Item(usize)}
#[derive(Clone)]
struct Hit{rect:(i32,i32,i32,i32),action:Action}
struct State{
 h:HWND, rows:Vec<Item>, group:Option<usize>,stage:Option<usize>,motion_off:bool,scroll:Scroll,hook:Option<HHOOK>,p:f32,outer:f32,v:f32,vo:f32,pointer:(f32,f32),last:f64,target:bool,
 enter:Option<f64>,away:Option<f64>,reselect:f64,shown:bool,hidden:bool,
 hits:Vec<Hit>,finger:Option<usize>,display:RECT,
 desktop:Vec<isize>, test:bool,benchmark:bool,assign:BTreeMap<PathBuf,usize>,
 frame:Option<Frame>, fonts:Option<Fonts>, icons:BTreeMap<(i32,i32),Vec<u32>>, timer_ms:u32,
 refreshed:f64, refresh:Option<std::sync::mpsc::Receiver<Vec<Item>>>, intent:GroupIntent, order:Order, ordered:[Vec<usize>;4],
}
thread_local!{static UI:RefCell<Option<State>>=const{RefCell::new(None)};}

fn appdir()->PathBuf{crate::store::root()}
fn marker()->PathBuf{appdir().join("native-icons.hidden")}
fn assignments()->PathBuf{appdir().join("orbit-groups.json")}
fn start_guard()->bool {
 use std::os::windows::process::CommandExt;
 let ok=std::env::current_exe().ok().is_some_and(|exe|std::process::Command::new(exe)
   .args(["--restore-native-after", &std::process::id().to_string()])
   .creation_flags(0x08000000).spawn().is_ok());
 GUARD.store(ok,std::sync::atomic::Ordering::Relaxed);ok
}

pub fn watchdog(pid:u32) {
 use windows::Win32::System::Threading::{OpenProcess,PROCESS_ACCESS_RIGHTS,WaitForSingleObject,INFINITE};
 let Ok(h)=(unsafe{OpenProcess(PROCESS_ACCESS_RIGHTS(0x00100000),false,pid)}) else{return};
 unsafe {let _=WaitForSingleObject(h,INFINITE);let _=CloseHandle(h);}
 let expected=pid.to_string();
 if fs::read_to_string(marker()).as_deref().ok()!=Some(expected.as_str()){return}
 if let Some(lv)=shell::hide::listview(){unsafe{let _=ShowWindow(lv,SW_SHOWNA);};let _=fs::remove_file(marker());}
}
fn group(p:&Path)->usize{
 use crate::domain::kind::Kind::*;
 match crate::domain::kind::Kind::of(p.extension().and_then(|x|x.to_str()),p.is_dir()){
  Some(Apps|Games)=>0,Some(Folders)=>1,Some(Images|Videos|Music)=>2,_=>3
 }
}
fn read(ass:&BTreeMap<PathBuf,usize>)->std::result::Result<Vec<Item>,String>{
 let dirs=shell::desktops();if dirs.is_empty(){return Err("Windows desktop unavailable".into())}
 let paths=shell::listed(&dirs)?;
 let mut rows:Vec<Item>=paths.into_iter().filter_map(|p|{
  let meta=fs::symlink_metadata(&p).ok()?;let n=p.file_name()?.to_string_lossy();
  if n.eq_ignore_ascii_case("desktop.ini")||meta.file_attributes()&0x6!=0{return None}
  let (icon,raw)=shell::info(&p);
  let name=String::from_utf16_lossy(&raw);
  let g=ass.get(&p).copied().filter(|x|*x<GROUPS.len()).unwrap_or_else(||group(&p));Some(Item{path:p,name,icon,g})
 }).collect();
 let trash=crate::domain::system::Sys::RecycleBin.path();
 let (icon,_)=shell::info(&trash);
 rows.push(Item{path:trash,name:"回收站".into(),icon,g:3});
 rows.sort_by(|a,b|a.g.cmp(&b.g).then(a.name.to_lowercase().cmp(&b.name.to_lowercase())).then(a.path.cmp(&b.path)));
 Ok(rows)
}

fn native_show(s:&mut State){
 if s.test{return}
 if s.desktop.is_empty()&&!marker().exists(){return}
 let mut handles=std::mem::take(&mut s.desktop);
 if let Some(lv)=shell::hide::listview(){if !handles.contains(&(lv.0 as isize)){handles.push(lv.0 as isize)}}
 for raw in handles{let h=HWND(raw as _);if unsafe{IsWindow(Some(h))}.as_bool(){unsafe{let _=ShowWindow(h,SW_SHOWNA);}}}
 if shell::hide::listview().is_some(){let _=fs::remove_file(marker());}
}
fn native_hide(s:&mut State){
 if s.test||s.rows.is_empty()||!GUARD.load(std::sync::atomic::Ordering::Relaxed){return}
 let Some(lv)=shell::hide::listview() else{return};
 if !unsafe{IsWindowVisible(lv)}.as_bool(){return}
 if fs::create_dir_all(appdir()).and_then(|_|fs::write(marker(),GetCurrentProcessIdSafe().to_string())).is_err(){return}
 s.desktop.push(lv.0 as isize);unsafe{let _=ShowWindow(lv,SW_HIDE);}
}
#[allow(non_snake_case)] fn GetCurrentProcessIdSafe()->u32{unsafe{GetCurrentProcessId()}}
pub fn create(test:bool)->bool{
 let assign=fs::read(assignments()).ok().and_then(|b|serde_json::from_slice::<BTreeMap<PathBuf,usize>>(&b).ok()).unwrap_or_default();
 let rows=match read(&assign){Ok(rows)=>rows,Err(e)=>{crate::report::log(&e);return false}};
 register(CLASS,Some(proc));
 let at=work_area_at((0,0));
 let h=unsafe{CreateWindowExW(WS_EX_LAYERED|WS_EX_TOOLWINDOW|WS_EX_NOACTIVATE,CLASS,w!("桌面浮环"),WS_POPUP,at.left,at.top,1,1,desk_host(),None,Some(inst()),None)}.ok();
 let Some(h)=h else{return false};
 let mut s=State{h,rows,group:None,stage:None,motion_off:reduce_motion(),scroll:Scroll::default(),hook:None,p:0.,outer:0.,v:0.,vo:0.,pointer:(-500.,-500.),last:now_ms(),target:false,enter:None,away:None,reselect:0.,
 shown:false,hidden:false,hits:vec![],finger:None,display:at,desktop:vec![],test,benchmark:false,assign,frame:None,fonts:None,icons:BTreeMap::new(),timer_ms:64,refreshed:now_ms(),refresh:None,intent:GroupIntent::default(),order:Order::load(),ordered:Default::default()};
 if !test{if let Some(active)=shell::orbit_startup(s.order.startup,false){s.order.startup=active;}}
 reorder(&mut s);
 if !test&&marker().exists(){native_show(&mut s);}
 if !test && start_guard() {native_hide(&mut s);}
 if !test{s.hook=unsafe{SetWindowsHookExW(WH_MOUSE_LL,Some(orbit_wheel_hook),Some(inst()),0)}.ok();}
 UI.with_borrow_mut(|v|*v=Some(s));true
}
pub fn close(){
 UI.with_borrow_mut(|v|if let Some(mut s)=v.take(){native_show(&mut s);unsafe{if let Some(h)=s.hook.take(){let _=UnhookWindowsHookEx(h);}let _=DestroyWindow(s.h);}});
}
pub fn repair(){
 UI.with_borrow_mut(|v|if let Some(s)=v.as_mut(){if let Some(owner)=desk_host(){unsafe{SetWindowLongPtrW(s.h,GWLP_HWNDPARENT,owner.0 as isize);}}if s.shown{paint(s);}native_hide(s)});
}
pub fn toggle(){
 UI.with_borrow_mut(|v|if let Some(s)=v.as_mut(){s.hidden=!s.hidden;s.target=false;s.enter=None;if !s.hidden{s.group=None;s.stage=None;s.scroll=Scroll::default();s.intent=GroupIntent::default();}});
}
pub fn reset_native(){
 UI.with_borrow_mut(|v|if let Some(s)=v.as_mut(){s.hidden=true;s.target=false;native_show(s);});
}
pub fn force_open(){
 UI.with_borrow_mut(|v|if let Some(s)=v.as_mut(){s.hidden=false;s.group=None;s.stage=None;s.scroll=Scroll::default();s.intent=GroupIntent::default();s.enter=None;s.away=None;s.target=true;
 refresh_later(s,now_ms());
 native_hide(s);s.reselect=now_ms()+1500.;paint(s);});
}
fn scale_for(r:RECT,n:i32)->i32{
 let by_height=((r.bottom-r.top)*100/700).clamp(55,180);
 let by_width=((r.right-r.left)*100/570).clamp(55,180);
 let dpi=unsafe{windows::Win32::UI::HiDpi::GetDpiForSystem()}.max(96) as i32;
 (n*(dpi*100/96).min(by_height).min(by_width)+50)/100
}
fn bounds(r:RECT)->(i32,i32,i32,i32){
 let z=|n|scale_for(r,n);
 let h=z(642);(r.left,r.top+(r.bottom-r.top-h)/2,z(456),h)
}
fn inside(x:i32,y:i32,rect:(i32,i32,i32,i32))->bool{let(a,b,w,h)=rect;x>=a&&x<a+w&&y>=b&&y<b+h}

fn ease(t:f32)->f32{let t=t.clamp(0.,1.);1.-(1.-t).powi(3)}
fn spring(x:&mut f32,v:&mut f32,target:f32,rate:f32,ms:f32){
 let dt=ms*0.001;let displacement=*x-target;let impulse=*v+rate*displacement;
 let decay=(-rate*dt).exp();*x=target+(displacement+impulse*dt)*decay;
 *v=(*v-rate*impulse*dt)*decay;
 if (*x-target).abs()<0.003&&v.abs()<0.11{*x=target;*v=0.;}
}
fn outer_target(s:&mut State,goal:f32,reduced:bool)->f32{
 if s.stage!=s.group&&(reduced||s.stage.is_none()||s.outer<0.10){
  s.stage=s.group;s.scroll=Scroll::default();s.finger=None;
 }
 if s.group.is_some()&&s.group==s.stage{goal}else{0.}
}
fn reduce_motion()->bool{
 let mut enabled=BOOL(1);
 unsafe{let _=SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION,0,Some((&mut enabled as *mut BOOL).cast()),SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));}
 !enabled.as_bool()
}
#[derive(Default)]
struct GroupIntent(Option<(usize,f64)>);
impl GroupIntent{
 fn update(&mut self,hit:Option<usize>,active:Option<usize>,now:f64)->Option<usize>{
  let Some(g)=hit.filter(|g|Some(*g)!=active) else{self.0=None;return None;};
  match self.0{
   Some((old,start)) if g==old=>{
    if now-start>=80.{self.0=None;Some(g)}else{None}
   }
   _=>{self.0=Some((g,now));None}
  }
 }
}
fn set_group(s:&mut State,g:usize){
 if s.group==Some(g){return;}
 s.group=Some(g);
 if s.stage.is_none(){s.stage=s.group;s.scroll=Scroll::default();}
 s.intent=GroupIntent::default();
}
fn refresh_later(s:&mut State,now:f64){
 if s.test || s.refresh.is_some() || now-s.refreshed<7000.{return;}
 s.refreshed=now;
 let (send,recv)=std::sync::mpsc::sync_channel(1);
 let assign=s.assign.clone();
 if std::thread::Builder::new().name("orbit-index".into()).spawn(move||{
  use windows::Win32::System::Ole::{OleInitialize,OleUninitialize};
  if unsafe{OleInitialize(None)}.is_err(){return;}
  if let Ok(rows)=read(&assign){let _=send.send(rows);}
  unsafe{OleUninitialize();}
 }).is_ok(){s.refresh=Some(recv);}
}
pub fn tick(){
 let mut interval=32;
 UI.with_borrow_mut(|v|{
  let Some(s)=v.as_mut() else{return};let now=now_ms();let dt=(now-s.last).clamp(0.,70.) as f32;s.last=now;
  let (x,y)=cursor_pos();
  let rect=bounds(s.display);let live=inside(x,y,rect);
  let hot=x>=s.display.left&&x<s.display.left+scale_for(s.display,24)&&y>=rect.1+scale_for(s.display,25)&&y<rect.1+rect.3-scale_for(s.display,25);
  let visible=!s.hidden&&(hot||(s.shown&&live))&&{
   let root=unsafe{GetAncestor(WindowFromPoint(POINT{x,y}),GA_ROOT)};
   root==s.h||is_desktop(root)
  };
  if !s.shown&&!s.target {
   if let Some(rx)=&s.refresh{
    match rx.try_recv(){
     Ok(rows)=>{s.rows=rows;s.refresh=None;reorder(s);}
     Err(std::sync::mpsc::TryRecvError::Disconnected)=>s.refresh=None,
     Err(std::sync::mpsc::TryRecvError::Empty)=>{},
    }
   }
   refresh_later(s,now);
  }
  if s.shown {interval=16;}
  if !s.target {
   if visible&&live&&s.shown&&s.p>0.20&&s.away.is_some(){s.target=true;s.away=None;s.enter=None;}
   else if visible&&hot {
    interval=16;
    let start=*s.enter.get_or_insert(now);
    if now-start>=40. {
     s.target=true;if s.p==0.{s.group=None;s.stage=None;s.scroll=Scroll::default();s.intent=GroupIntent::default();}s.away=None;s.finger=None;
    }
   }else{s.enter=None;}
  } else if (visible&&live||now<s.reselect)&&!s.hidden {s.away=None;}else{
   if now-*s.away.get_or_insert(now)>85. {s.target=false;s.enter=None;}
  }
  let candidate=if s.target&&visible&&live{
   chosen(s,(x-rect.0,y-rect.1)).and_then(|i|match s.hits[i].action{Action::Group(g)=>Some(g),_=>None})
  }else{None};
  if let Some(g)=s.intent.update(candidate,s.group,now){set_group(s,g);}
  let (old,old_outer,old_scroll)=(s.p,s.outer,s.scroll.at);
  let goal=if s.target{1.}else{0.};
  let reduced=s.motion_off;let inner_goal=outer_target(s,goal,reduced);
  if reduced{s.p=goal;s.outer=inner_goal;s.v=0.;s.vo=0.;}
  else{spring(&mut s.p,&mut s.v,goal,if s.target{OPEN_RATE}else{CLOSE_RATE},dt);
       spring(&mut s.outer,&mut s.vo,inner_goal,if inner_goal>0.{38.}else{55.},dt);}
  if s.group.is_some() {
   if reduced{s.scroll.at=s.scroll.target;s.scroll.velocity=0.;}
   else{spring(&mut s.scroll.at,&mut s.scroll.velocity,s.scroll.target,27.,dt);}
  }
  let factor=if reduced{1.}else{1.-(-dt/23.).exp()};
  let (tx,ty)=if visible&&live{((x-rect.0) as f32,(y-rect.1) as f32)}else{(-500.,-500.)};
  let (dx,dy)=(tx-s.pointer.0,ty-s.pointer.1);
  s.pointer.0+=dx*factor;s.pointer.1+=dy*factor;
  let moving=old!=s.p||old_outer!=s.outer||old_scroll!=s.scroll.at||(s.p>0.2&&dx.abs()+dy.abs()>1.);
  if moving||s.target&& !s.shown {paint(s);interval=16;}
  if s.p==0.&&s.shown {unsafe{let _=ShowWindow(s.h,SW_HIDE);}s.shown=false;s.hit_clear();}
  if s.timer_ms!=interval {s.timer_ms=interval;crate::tray::timers::set(TIMER,Some(interval));}
 });
}
impl State{fn hit_clear(&mut self){self.hits.clear();self.finger=None;}}

fn angle(n:usize,i:usize)->f32{if n<=1{0.}else{-1.05+2.10*i as f32/(n-1) as f32}}
fn point(origin:(i32,i32),radius:f32,a:f32)->(i32,i32){
 (origin.0+(radius*a.cos()).round() as i32,origin.1+(radius*a.sin()).round() as i32)
}

fn capsule(f:&mut Frame,rr:(i32,i32,i32,i32),rad:f32,alpha:f32,hot:f32){
 let q=|v:f32|(alpha*v).round().clamp(0.,255.) as u8;
 let mut c=f.canvas();
 let lerp=|a:u32,b:u32|(0..3).fold(0,|out,i|{
  let j=i*8;let x=(a>>j&255) as f32;let y=(b>>j&255) as f32;
  out|(((x+(y-x)*hot.clamp(0.,1.)).round() as u32)<<j)
 });
 let top=lerp(0x252729,0x40434A);
 let bottom=lerp(0x16171A,0x282B31);
 let base=(rr.0,rr.1+2,rr.2,rr.3+3);
 c.rrect(base,rad,(premul(0x000000,q(35.)),premul(0x000000,q(67.))),(0,i32::MAX),false);
 c.rrect(rr,rad,(premul(top,q(239.)),premul(bottom,q(242.))),(0,i32::MAX),false);
 c.rrect(rr,rad,(premul(0xD5D6DC,q(29.+hot*36.)),premul(0xA1A4AF,q(12.+hot*20.))),(0,i32::MAX),true);
}
fn dial(c:&mut crate::render::Canvas,(cx,cy):(i32,i32),r:f32,tint:u32,alpha:f32,hot:f32,active:bool,kind:usize) {
 // Four silhouettes share the same drawing grid, line weight, and cap style.
 const APPS:&[&[(f32,f32)]]=&[
  &[(-8.,-8.),(-2.,-8.),(-2.,-2.),(-8.,-2.),(-8.,-8.)],
  &[(2.,-8.),(8.,-8.),(8.,-2.),(2.,-2.),(2.,-8.)],
  &[(-8.,2.),(-2.,2.),(-2.,8.),(-8.,8.),(-8.,2.)],
  &[(2.,2.),(8.,2.),(8.,8.),(2.,8.),(2.,2.)]];
 const PROJECTS:&[&[(f32,f32)]]=&[
  &[(-10.,-4.),(-10.,-7.),(-4.,-7.),(-2.,-5.),(8.,-5.),(10.,-3.),(8.,7.),(-9.,7.),(-10.,-4.)],
  &[(-9.,-2.),(9.,-2.)]];
 const MEDIA:&[&[(f32,f32)]]=&[
  &[(-8.,-7.),(8.,-7.),(10.,-5.),(10.,5.),(8.,7.),(-8.,7.),(-10.,5.),(-10.,-5.),(-8.,-7.)],
  &[(-2.,-3.),(4.,0.),(-2.,3.),(-2.,-3.)]];
 const FILES:&[&[(f32,f32)]]=&[
  &[(-6.,-9.),(2.,-9.),(7.,-4.),(7.,9.),(-6.,9.),(-6.,-9.)],
  &[(2.,-9.),(2.,-4.),(7.,-4.)],
  &[(-3.,0.),(4.,0.)],
  &[(-3.,4.),(4.,4.)]];
 let glyph=[APPS,PROJECTS,MEDIA,FILES][kind];
 let gain=if active{1.}else{0.48+hot*0.32};
 let sc=r/20.;
 let sat=|v:f32|v.clamp(0.,1.);
 let cap=r.ceil() as i32+3;
 for y in (cy-cap).max(0)..(cy+cap).min(c.h) {
  for x in (cx-cap).max(0)..(cx+cap).min(c.w) {
   let (dx,dy)=((x-cx) as f32,(y-cy) as f32);
   let radius=dx.hypot(dy);if radius>r+3.{continue;}
   let i=(y*c.w+x) as usize;
   let mut p=c.px[i];
   let shade=sat((r+2.-(dx.hypot(dy-2.)))/3.)*alpha;
   p=over(p,premul(0x090A0F,(shade*75.) as u8));
   let cover=sat(r+0.55-radius)*alpha;
   if cover>0. {
    let g=(36.-10.*sat((dy/r+1.)*0.5)+8.*gain) as u32;
    let field=(g<<16)|((g+2)<<8)|(g+6);
    p=over(p,premul(field,(cover*240.) as u8));
    let bounce=sat(1.-radius/r)*sat((dy/r+1.)*0.8)*cover;
    p=over(p,premul(tint,(bounce*(28.+gain*35.)) as u8));
    let rim=sat(1.1-(radius-r+0.9).abs())*cover;
    p=over(p,premul(if active{tint}else{0xAAB1BF},(rim*(40.+gain*88.)) as u8));
   }
   if radius<r*0.75 {
    let (u,v)=(dx/sc,dy/sc);
    let mut distance=f32::MAX;
    for path in glyph {for line in path.windows(2) {
     let [(ax,ay),(bx,by)]=[line[0],line[1]];
     let (ex,ey)=(bx-ax,by-ay);
     let n=sat(((u-ax)*ex+(v-ay)*ey)/(ex*ex+ey*ey));
     distance=distance.min((u-ax-n*ex).hypot(v-ay-n*ey));
    }}
    let stroke=sat((0.78-distance)*sc+0.52)*alpha;
    p=over(p,premul(tint,(stroke*(207.+48.*gain)) as u8));
   }
   c.px[i]=p;
  }
 }
}
fn hover_at(s:&State,x:i32,y:i32,depth:i32)->f32{
 let d=(s.pointer.0-x as f32).hypot(s.pointer.1-y as f32);
 let t=(1.-d/depth.max(1) as f32).clamp(0.,1.);
 t*t*(3.-2.*t)
}

fn font(px:i32,face:&str)->HFONT{
 let mut f=LOGFONTW{lfHeight:-px,lfWeight:500,lfQuality:CLEARTYPE_QUALITY,..Default::default()};
 for(d,c) in f.lfFaceName.iter_mut().zip(face.encode_utf16()){*d=c;}
 unsafe{CreateFontIndirectW(&f)}
}
fn text(f:&Frame,ff:HFONT,txt:&str,(x,y,w,h):(i32,i32,i32,i32)){
 f.text(ff,txt,RECT{left:x,top:y,right:x+w,bottom:y+h},DT_CENTER|DT_VCENTER|DT_SINGLELINE|DT_END_ELLIPSIS);
}
struct Fonts { key:i32, sm:HFONT, label:HFONT }
impl Drop for Fonts {
 fn drop(&mut self){unsafe{for f in [self.sm,self.label]{let _=DeleteObject(f.into());}}}
}
fn image(f:&mut Frame,cache:&mut BTreeMap<(i32,i32),Vec<u32>>,index:i32,(x,y):(i32,i32),px:i32,alpha:f32){
 if cache.len()>=192&&!cache.contains_key(&(index,px)){cache.clear();}
 if !cache.contains_key(&(index,px)){
  let Some(mut icon)=crate::layered::Dib::new(px,px) else{return};f.target(&icon);
  crate::shell::draw_icon(f.dc(),index,(0,0),px);f.sync();f.target(&f.mask);
  cache.insert((index,px),icon.px().to_vec());
 }
 let tint=(alpha*255.).round() as u32;let icon=&cache[&(index,px)];
 let ox=x-px/2;let oy=y-px/2;
 let c=f.canvas();
 for row in 0..px {for col in 0..px{
  let (dx,dy)=(ox+col,oy+row);
  if dx<0||dx>=c.w||dy<0||dy>=c.h {continue;}
  let src=icon[(row*px+col) as usize];if src==0{continue;}
  let k=(dy*c.w+dx) as usize;
  c.px[k]=over(c.px[k],crate::render::fade(src,tint));
 }}
}
fn text_layers(f:&mut Frame,areas:&[((i32,i32,i32,i32),f32)]) {
 f.sync();
 let (w,h)=(f.w,f.h);
 let src=f.mask.px();
 let dst=f.canvas.px();
 for &((x0,y0,x1,y1),opacity) in areas {
  for y in y0.max(1)..y1.min(h-2) {for x in x0.max(1)..x1.min(w-1){
   let k=(y*w+x) as usize;let p=src[k];if p==0{continue;}
   let a=(((p&255)+(p>>8&255)+(p>>16&255)) as f32*opacity/3.).round() as u8;
   for (d,q) in [(w as usize,((a as u16*155)/255) as u8),(w as usize-1,a/3),(w as usize+1,a/3),(2*w as usize,a/3)] {
    dst[k+d]=over(dst[k+d],premul(0x090A0C,q));
   }
  }}
 }
 for &((x0,y0,x1,y1),opacity) in areas {
  for y in y0.max(0)..y1.min(h) {for x in x0.max(0)..x1.min(w){
   let k=(y*w+x) as usize;let p=src[k];if p==0{continue;}
   let a=(((p&255)+(p>>8&255)+(p>>16&255)) as f32*opacity/3.).round() as u8;
   dst[k]=over(dst[k],premul(INK,a));
  }}
 }
}
#[derive(Default)]
struct Scroll { target:f32, at:f32, velocity:f32 }
impl Scroll{
 fn wheel(&mut self,raw:i32,len:usize)->bool{
  if raw==0||len<2{return false;}
  // Preserve high-resolution wheel deltas. Shift both coordinates by a whole turn
  // only when necessary, so velocity and the currently displayed item do not jump.
  if self.at.abs()>2048.{
   let whole=(self.at/len as f32).trunc()*len as f32;
   self.at-=whole;self.target-=whole;
  }
  self.target-=(raw as f32/120.).clamp(-12.,12.);
  true
 }
}
fn wheel_index(slot:i32,len:usize)->usize{slot.rem_euclid(len as i32) as usize}
fn reorder(s:&mut State){
 s.ordered=std::array::from_fn(|g|original_items(s,g));
}
fn original_items(s:&State,g:usize)->Vec<usize>{
 let indices=s.rows.iter().enumerate().filter_map(|(i,r)|(r.g==g).then_some((r.path.as_path(),i))).collect::<BTreeMap<_,_>>();
 let sorted=s.order.sorted(g,&s.rows.iter().filter(|r|r.g==g).map(|r|r.path.clone()).collect::<Vec<_>>());
 sorted.iter().filter_map(|p|indices.get(p.as_path()).copied()).collect()
}
fn entries(s:&State)->Vec<Entry>{
 s.rows.iter().map(|r|Entry{name:r.name.clone(),path:r.path.clone(),group:r.g,icon:r.icon}).collect()
}
pub fn apply_order(order:Order){
 UI.with_borrow_mut(|v|if let Some(s)=v.as_mut(){
  s.order=order;reorder(s);s.scroll=Scroll::default();s.intent=GroupIntent::default();
  if s.shown{paint(s);}
 });
}
pub fn open_settings(owner:HWND){
 let input=UI.with_borrow_mut(|v|v.as_mut().map(|s|{
  s.target=false;s.enter=None;s.away=None;s.intent=GroupIntent::default();
  (s.order.clone(),entries(s))
 }));
 if let Some((order,entries))=input{let _=orbit_settings::show(owner,order,entries,false);}
}
fn roll(s:&mut State,raw:i32){
 if !s.target||s.p<0.58{return}
 let Some(g)=s.group else{return};if s.stage!=s.group{return;}
 let len=s.rows.iter().filter(|r|r.g==g).count();
 if s.scroll.wheel(raw,len){s.finger=None;}
}
unsafe extern "system" fn orbit_wheel_hook(code:i32,wp:WPARAM,lp:LPARAM)->LRESULT{
 if code>=0&&wp.0 as u32==WM_MOUSEWHEEL {
  let m=&*(lp.0 as *const MSLLHOOKSTRUCT);
  let hit=UI.try_with(|u|{
   let v=u.try_borrow().ok()?;
   let s=v.as_ref()?;
      if !s.shown||!s.target||s.p<0.58||s.hidden||s.group.is_none()||s.group!=s.stage||!inside(m.pt.x,m.pt.y,bounds(s.display)){return None}
   if s.rows.iter().filter(|r|Some(r.g)==s.group).take(2).count()<2{return None}
   let root=GetAncestor(WindowFromPoint(m.pt),GA_ROOT);
   (root==s.h||is_desktop(root)).then_some(s.h)
  }).ok().flatten();
  if let Some(h)=hit {
   if PostMessageW(Some(h),WM_ORBIT_SCROLL,WPARAM(m.mouseData as usize),LPARAM(0)).is_ok(){return LRESULT(1)}
  }
 }
 CallNextHookEx(None,code,wp,lp)
}
fn paint(s:&mut State){
 if s.p==0.&&!s.target{return}
 let (x,y,w,h)=bounds(s.display);let sh=|n|scale_for(s.display,n);
 let Some(mut f)=s.frame.take().filter(|f|f.w==w&&f.h==h).or_else(||Frame::new(w,h)) else{return};
 f.target(&f.mask);f.clear_mask();f.canvas().px.fill(0);
 let mut labels=Vec::with_capacity(25);
 let p=s.p.clamp(0.,1.);let q_outer=s.outer.clamp(0.,1.)*p;let center=(sh(17),h/2);
 let radius=|base:i32,fraction:f32|sh(base) as f32*(0.76+0.24*fraction);

 let key=sh(100);
 if s.fonts.as_ref().is_none_or(|f| f.key!=key) {
  unsafe{SelectObject(f.dc(),GetStockObject(DEFAULT_GUI_FONT));}
  s.fonts=Some(Fonts{key,sm:font(sh(13),"Segoe UI"),label:font(sh(13),"Segoe UI")});
 }
 let Fonts{sm,label,..}=*s.fonts.as_ref().unwrap();
 s.hits.clear();
 for (slot,&i) in s.order.groups.iter().enumerate(){ let name=GROUPS[i];
  let q=if s.motion_off{p}else{ease((p-0.021*slot as f32)/(1.-0.021*slot as f32))};
  let a=angle(4,slot)*(0.96+0.04*q);
  let (bx,by)=point(center,radius(INNER,q),a);
  let active=s.group==Some(i);
  let hot=hover_at(s,bx,by,sh(55));
  let rr=(bx-sh(34),by-sh(36),bx+sh(34),by+sh(35));
  let tint=PALETTE[i];
  let k=sh(25) as f32;
  let center=(bx,by-sh(9));
  f.canvas().rrect(rr,sh(16) as f32,(premul(0x000000,1),premul(0x000000,1)),(0,i32::MAX),false);
  dial(&mut f.canvas(),center,k,tint,q,hot,active,i);
  let tr=(bx-sh(34),by+sh(20),bx+sh(34),by+sh(35));
  text(&f,label,name,(tr.0,tr.1,tr.2-tr.0,tr.3-tr.1));
  labels.push((tr,q*(if active{1.}else{0.85+hot*0.15})));
  s.hits.push(Hit{rect:(rr.0,rr.1,rr.2-rr.0,rr.3-rr.1),action:Action::Group(i)});
 }
 if let Some(g)=s.stage {
  let selected=&s.ordered[g];let n=selected.len().min(VISIBLE_ITEMS);

  let offset=s.scroll.at;
  let start=offset.floor() as i32;
  for virtual_slot in (start..start+n as i32+1).filter(|_|n!=0&&q_outer>0.035){
   let i=selected[wheel_index(virtual_slot,selected.len())];
   let slot=virtual_slot as f32-offset;
   let out=(-slot).max(slot-(n.saturating_sub(1) as f32)).max(0.);
   let edge=(1.-out*2.6).clamp(0.,1.);
   if edge<0.15||(n==1&&virtual_slot!=start){continue;}
   let a=if n<=1{0.}else{-1.05+2.10*slot/(n-1) as f32};
   let (bx,by)=point(center,radius(OUTER,q_outer),a);
   let hot=hover_at(s,bx,by,sh(54))*q_outer;
   let mag=if s.motion_off{0.}else{hot};
   let size=(sh(44) as f32+sh(8) as f32*mag).round() as i32;
   let rr=(bx-sh(48),by-sh(34),bx+sh(48),by+sh(36));
   let show=q_outer*edge;
   if show>0.04 {
    f.canvas().rrect(rr,sh(14) as f32,(premul(0x000000,1),premul(0x000000,1)),(0,i32::MAX),false);
    if hot>0.07 {capsule(&mut f,rr,sh(14) as f32,show*hot*0.54,hot);}
    image(&mut f,&mut s.icons,s.rows[i].icon,(bx,by-sh(10)),size,show);
    let tr=(rr.0+sh(3),by+sh(19),rr.2-sh(3),by+sh(36));
    text(&f,sm,&s.rows[i].name,(tr.0,tr.1,tr.2-tr.0,tr.3-tr.1));
    labels.push((tr,show*(0.87+hot*0.13)));
   }
   if edge*q_outer>=0.80&&s.stage==s.group {
    s.hits.push(Hit{rect:(rr.0,rr.1,rr.2-rr.0,rr.3-rr.1),action:Action::Item(i)});
   }
  }
  if selected.is_empty()&&q_outer>0.12 {
   let (x,y)=point(center,radius(OUTER,q_outer),0.);
   text(&f,sm,"暂无项目",(x-sh(47),y-sh(12),sh(94),sh(24)));
   labels.push(((x-sh(47),y-sh(12),x+sh(47),y+sh(12)),q_outer));

  }
 }

 text_layers(&mut f,&labels);
 unsafe{SelectObject(f.dc(),GetStockObject(DEFAULT_GUI_FONT));}
 if s.test && !s.benchmark && s.p==1. && s.outer==1. {write_demo(&mut f);}
 f.present(s.h,(x,y),255);s.frame=Some(f);
 if !s.shown {
  unsafe{let _=SetWindowPos(s.h,Some(HWND_BOTTOM),0,0,0,0,SWP_NOSIZE|SWP_NOMOVE|SWP_NOACTIVATE|SWP_SHOWWINDOW);}
  s.shown=true;
 }
}
fn chosen(s:&State,(x,y):(i32,i32))->Option<usize>{
 if s.p<0.58{return None}
 s.hits.iter().rposition(|h|inside(x,y,h.rect))
}
fn left(s:&mut State,hit:usize)->Option<PathBuf>{
 let h=s.hits.get(hit)?.clone();
 let launch=match h.action{
  Action::Group(g)=>{set_group(s,g);s.finger=None;None}
  Action::Item(i)=>{let path=s.rows.get(i)?.path.clone();s.target=false;s.enter=None;s.away=None;Some(path)}
 };
 paint(s);
 launch
}
fn activate_at(pt:(i32,i32),open:impl FnOnce(&Path)){
 // ShellExecuteExW can dispatch window messages on this thread. Release UI first.
 let path=UI.with_borrow_mut(|u|{
  let s=u.as_mut()?;
  let hit=chosen(s,pt)?;
  left(s,hit)
 });
 if let Some(path)=path{open(&path);}
}
fn move_menu(h:HWND,hit:usize){
 let item=UI.with_borrow(|u|u.as_ref().and_then(|s|match s.hits.get(hit)?.action {
  Action::Item(i) if crate::domain::system::Sys::of(&s.rows[i].path).is_none()=>Some(s.rows[i].clone()), _=>None}));
 let Some(i)=item else{return};let m=menu();
 for(g,n)in GROUPS.iter().enumerate(){item_fn(m,g+1,n,i.g==g);}
 let ans=popup(h,m,false);if ans==0||ans>GROUPS.len(){return}
 UI.with_borrow_mut(|v|if let Some(s)=v.as_mut(){
  s.assign.insert(i.path,ans-1);s.refresh=None;s.refreshed=now_ms();
  if !s.test {let _ = persist(&s.assign);}
  refresh_later(s,now_ms());s.scroll=Scroll::default();s.finger=None;s.target=true;s.reselect=now_ms()+350.;paint(s);
 });
}
fn item_fn(m:HMENU,id:usize,s:&str,checked:bool){item(m,id,s,checked);}
fn persist(a:&BTreeMap<PathBuf,usize>)->io::Result<()>{
 fs::create_dir_all(appdir())?;let dst=assignments();let tmp=dst.with_extension("tmp");
 crate::store::synced(&tmp,&serde_json::to_vec(a).map_err(io::Error::other)?)?;fs::rename(tmp,dst)
}
unsafe extern "system" fn proc(h:HWND,m:u32,wp:WPARAM,lp:LPARAM)->LRESULT{
 match m{
 WM_MOUSEACTIVATE=>return LRESULT(MA_NOACTIVATE as isize),
 WM_MOUSEMOVE=>{},
  WM_LBUTTONUP=>activate_at(xy(lp),|path|{
  let live=UI.with_borrow(|u|u.as_ref().is_some_and(|s|!s.test));
  if live{shell::open(path);}
 }),
 WM_RBUTTONUP=>{let i=UI.with_borrow(|u|u.as_ref().and_then(|s|chosen(s,xy(lp))));if let Some(i)=i{move_menu(h,i)}}
 WM_MOUSEWHEEL|WM_ORBIT_SCROLL=>UI.with_borrow_mut(|u|if let Some(s)=u.as_mut(){roll(s,wheel(wp));}),
 WM_KEYDOWN if wp.0==VK_ESCAPE.0 as usize=>UI.with_borrow_mut(|u|if let Some(s)=u.as_mut(){s.target=false;s.enter=None;s.away=None;}),
 WM_SETTINGCHANGE=>UI.with_borrow_mut(|u|if let Some(s)=u.as_mut(){s.motion_off=reduce_motion();}),
 WM_DISPLAYCHANGE=>UI.with_borrow_mut(|u|if let Some(s)=u.as_mut(){s.display=work_area_at((0,0));if s.shown{paint(s);}}),
 _=>return DefWindowProcW(h,m,wp,lp)}
 LRESULT(0)
}

#[cfg(test)]
mod tests{
 use super::*;
 #[test]fn scroll_fractional_wrap_and_reverse(){
  let mut s=Scroll::default();
  assert!(s.wheel(35,12));assert!((s.target+35./120.).abs()<0.001);
  assert!(s.wheel(-35,12));assert_eq!(s.target,0.);
  assert!(s.wheel(120,12));assert_eq!(wheel_index(s.target as i32,12),11);
  assert!(s.wheel(-120,12));assert_eq!(wheel_index(s.target as i32,12),0);
  for _ in 0..48{assert!(s.wheel(-120,12));}
  assert_eq!(s.target,48.);assert_eq!(wheel_index(48,12),0);
  s.at=2067.;s.target=2068.;s.velocity=2.;
  s.wheel(-120,12);assert_eq!(wheel_index(s.at as i32,12),3);assert_eq!(s.target-s.at,2.);assert_eq!(s.velocity,2.);
  assert!(!s.wheel(120,1));assert!(!s.wheel(120,0));
 }
 #[test]fn hover_intent_waits_and_switches_without_click(){
  let mut i=GroupIntent::default();
  assert_eq!(i.update(Some(0),None,0.),None);
  assert_eq!(i.update(Some(0),None,81.),Some(0));
  assert_eq!(i.update(Some(1),Some(0),100.),None);
  assert_eq!(i.update(None,Some(0),150.),None);
  assert_eq!(i.update(Some(1),Some(0),182.),None);
  assert_eq!(i.update(Some(1),Some(0),263.),Some(1));
 }
 #[test]fn arcs_and_group_order(){
  assert!(angle(4,0)<angle(4,1));assert_eq!(angle(1,0),0.);
  assert_eq!(point((0,0),120.,0.),(120,0));
  assert!((ease(0.5)-0.875).abs()<0.001);
  let (mut p,mut v)=(0.,0.);for _ in 0..8{spring(&mut p,&mut v,1.,23.,16.);} assert!(p>0.76&&p<1.0); let before=p;spring(&mut p,&mut v,0.,31.,16.);assert!((p-before).abs()<0.12);for _ in 0..35{spring(&mut p,&mut v,0.,31.,16.);}assert_eq!(p,0.);
  assert_eq!(group(Path::new("synthetic.lnk")),0);
  assert_eq!(group(Path::new("synthetic.mp4")),2);
  let p=bounds(RECT{left:0,top:0,right:700,bottom:440});
  assert!(p.1>=0&&p.1+p.3<=440);
  let positions=(0..8).map(|i|point((17,255),224.,angle(8,i))).collect::<Vec<_>>();
  assert!(positions.windows(2).all(|p|(p[0].0-p[1].0).abs()+(p[0].1-p[1].1).abs()>48));
 }
}

fn write_demo(f:&mut Frame){
 let path=appdir().join("visual-check.bmp");

 let w=f.w as usize;let h=f.h as usize;
 let px=f.canvas.px();
 let mut out=Vec::with_capacity(54+w*h*4);
 out.extend_from_slice(b"BM");
 out.extend_from_slice(&((54+w*h*4) as u32).to_le_bytes());
 out.extend_from_slice(&0u32.to_le_bytes());
 out.extend_from_slice(&54u32.to_le_bytes());
 out.extend_from_slice(&40u32.to_le_bytes());
 out.extend_from_slice(&(w as i32).to_le_bytes());
 out.extend_from_slice(&(-(h as i32)).to_le_bytes());
 out.extend_from_slice(&1u16.to_le_bytes());
 out.extend_from_slice(&32u16.to_le_bytes());
 out.extend_from_slice(&[0;24]);
 for (n,&i) in px.iter().enumerate(){
   let (x,y)=(n%w,n/w);
   let base=if x%18==0||y%18==0{0xff292A30}else if (x+y)%257<38&&x/44%3==0{0xff646875}else{0xff111217};
   out.extend_from_slice(&over(base,i).to_le_bytes());
 }
 let _=fs::create_dir_all(appdir());
 let _=fs::write(path,out);
}

pub fn smoke() {
 UI.with_borrow_mut(|v| if let Some(s)=v.as_mut() {
  // Public shell executables used only for visual color, never opened.
  let win=std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(||PathBuf::from(r"C:\Windows"));
  let ex=["explorer.exe","notepad.exe","regedit.exe","System32\\mspaint.exe","System32\\calc.exe","System32\\cmd.exe","System32\\Taskmgr.exe","System32\\SnippingTool.exe"];
  s.rows=ex.iter().cycle().take(13).enumerate().map(|(i,e)|{let path=win.join(e);let (icon,_)=shell::info(&path);Item{path:win.join(format!("orbit-synthetic-{i:02}")),name:format!("示例 {}",i+1),icon,g:0}}).collect();
  reorder(s);s.p=1.;s.outer=0.;s.target=true;paint(s);
  let count=s.hits.len();
  let enter=s.intent.update(Some(0),None,0.).is_none();
  let opened=s.intent.update(Some(0),None,81.);
  if let Some(g)=opened{set_group(s,g);}
  s.outer=1.;paint(s);
  let btns=s.hits.iter().filter(|a|matches!(a.action,Action::Item(_))).count();
  let actual=unsafe{IsWindowVisible(s.h)}.as_bool();
  let initial=s.group;
  let first=|s:&State|s.hits.iter().find_map(|h|match h.action{Action::Item(i)=>Some(i),_=>None});
  let before=first(s); roll(s,-120); s.scroll.at=s.scroll.target as f32;paint(s);
  let forward=first(s);roll(s,120);s.scroll.at=s.scroll.target as f32;paint(s);
  let backwards=first(s);
  roll(s,120);s.scroll.at=s.scroll.target;paint(s);let wrapped=first(s)==Some(12);
  roll(s,-120);s.scroll.at=s.scroll.target;paint(s);
  let wheel_verified=before==Some(0)&&forward==Some(1)&&backwards==before&&wrapped&&first(s)==before;
  let label_hit=s.hits.iter().rposition(|hit|matches!(hit.action,Action::Item(0))).is_some_and(|i|{
    let (x,y,w,h)=s.hits[i].rect;chosen(s,(x+w/2,y+h-6))==Some(i)
  });
  // Evaluate the same physics used by tick, including reversals and reduced motion.
  let (mut pp,mut vv)=(0.,0.);
  for _ in 0..6 {spring(&mut pp,&mut vv,1.,OPEN_RATE,16.);}
  let opening=pp;
  spring(&mut pp,&mut vv,0.,CLOSE_RATE,16.);
  let reverse=pp;
  for _ in 0..9 {spring(&mut pp,&mut vv,0.,CLOSE_RATE,16.);}
  let motion_verified=opening>0.75&&opening<1.0&&(reverse-opening).abs()<0.16&&pp<0.10;
  s.group=Some(1);let before_stage=s.stage;
  let held=outer_target(s,1.,false)==0.&&s.stage==before_stage;
  s.outer=0.05;let switched=outer_target(s,1.,false)==1.&&s.stage==Some(1);
  s.group=Some(0);s.outer=1.;
  let reduced_instant=outer_target(s,1.,true)==1.&&s.stage==Some(0);
  let category_transition=held&&switched&&reduced_instant;
  s.outer=1.;paint(s);
  s.hidden=true;s.target=false;s.p=0.;unsafe{let _=ShowWindow(s.h,SW_HIDE);}s.shown=false;
  let hidden=!unsafe{IsWindowVisible(s.h)}.as_bool();
  s.hidden=false;s.target=true;s.p=1.;paint(s);
  let restored=unsafe{IsWindowVisible(s.h)}.as_bool();
  s.benchmark=true;
  let settings_verified=orbit_settings::smoke(s.h,entries(s));
  let mut samples=Vec::new();
  for frame in 0..100 {
   s.scroll.at=(frame%73) as f32/24.;
   s.pointer=(scale_for(s.display,220+frame%95) as f32,scale_for(s.display,145+frame%250) as f32);
   s.p=0.64+(frame%33) as f32/100.;
   s.outer=0.75+(frame%22) as f32/100.;
   let start=std::time::Instant::now();paint(s);
   if frame>=10 {samples.push(start.elapsed().as_secs_f64()*1000.);}
  }
  s.benchmark=false;
  samples.sort_by(f64::total_cmp);
  let _=fs::write(appdir().join("paint-benchmark.json"),serde_json::json!({"median_ms":samples[45],"p95_ms":samples[85],"frames":90,"bounds":bounds(s.display)}).to_string());
  let receipt=serde_json::json!({"groups":count,"outer_icons":btns,"rendered":actual,"collapsed":hidden,"restored":restored,"selected_group":initial,"wheel_step_verified":wheel_verified,"label_hit":label_hit,"motion_verified":motion_verified,"category_transition":category_transition,"hover_verified":enter&&opened==Some(0),"wheel_wrap_verified":wrapped,"settings_verified":settings_verified,"desk_visibility_writes":false});
  let _=fs::write(appdir().join("visual-check.json"),receipt.to_string());
 });
 // Simulate the shell calling back into the native window while handling a click.
 let mut clicks=0;
 for _ in 0..2 {
  let chosen_item=UI.with_borrow_mut(|u|{
   let s=u.as_mut()?;
   s.target=true; s.p=1.; s.outer=1.; paint(s);
   let hit=s.hits.iter().find(|h|matches!(h.action,Action::Item(_)))?;
   let Action::Item(i)=hit.action else{return None};
   let (x,y,w,h)=hit.rect;
   Some((s.h,(x+w/2,y+h/2),s.rows.get(i)?.path.clone()))
  });
  if let Some((hwnd,pt,expected))=chosen_item{
   activate_at(pt,|path|{
    unsafe {let _=SendMessageW(hwnd,WM_SETTINGCHANGE,Some(WPARAM(0)),Some(LPARAM(0)));}
    let closed=UI.with_borrow(|u|u.as_ref().is_some_and(|s|!s.target));
    if path==expected&&closed{clicks+=1;}
   });
  }
 }
 let file=appdir().join("visual-check.json");
 let mut receipt:serde_json::Value=serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
 receipt["click_launch_reentry_verified"]=serde_json::json!(clicks==2);
 fs::write(file,receipt.to_string()).unwrap();
}
