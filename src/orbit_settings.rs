
use crate::win::*;
use serde::{Deserialize,Serialize};
use std::{cell::RefCell,collections::{BTreeMap,BTreeSet},fs,path::{Path,PathBuf}};
use windows::{core::*,Win32::{Foundation::*,Graphics::Gdi::*,Storage::FileSystem::*,UI::{Controls::*,Shell::{SetWindowSubclass,RemoveWindowSubclass,DefSubclassProc},Input::KeyboardAndMouse::{EnableWindow,SetFocus,IsWindowEnabled},WindowsAndMessaging::*}}};

const CLASS:PCWSTR=w!("RedMonkey.DesktopOrbit.Settings");
const NAMES:[&str;4]=["应用","项目","媒体","文件"];
const GROUPS:u16=201;
const ITEMS:u16=202;
const LEFT_UP:u16=203;
const LEFT_DOWN:u16=204;
const RIGHT_UP:u16=205;
const RIGHT_DOWN:u16=206;
const RESET:u16=207;
const STARTUP:u16=208;
const SAVE:u16=1;
const CANCEL:u16=2;

#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
pub struct Order{
 pub groups:[usize;4],
 pub items:BTreeMap<usize,Vec<PathBuf>>,
 #[serde(default="startup_default")]
 pub startup:bool,
}
fn startup_default()->bool{true}
impl Default for Order{
 fn default()->Self{Self{groups:[0,1,2,3],items:BTreeMap::new(),startup:true}}
}
impl Order{
 fn path()->PathBuf{crate::store::root().join("orbit-order.json")}
 fn clean(mut self)->Self{
  let mut group=self.groups;group.sort_unstable();if group!=[0,1,2,3]{self.groups=[0,1,2,3];}
  self.items.retain(|g,list|{
   let mut seen=BTreeSet::new();list.retain(|p|seen.insert(p.clone()));*g<4&&!list.is_empty()
  });self
 }
 pub fn load()->Self{fs::read(Self::path()).ok().and_then(|b|serde_json::from_slice::<Self>(&b).ok()).unwrap_or_default().clean()}
 pub fn save_at(&self,path:&Path)->std::io::Result<()>{
  let base=path.parent().ok_or_else(||std::io::Error::other("missing settings directory"))?;
  fs::create_dir_all(base)?;
  let temp=path.with_extension("stage");
  let bytes=serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?;
  crate::store::synced(&temp,&bytes)?;
  let a=wide_path(&temp);let b=wide_path(path);
  unsafe{MoveFileExW(PCWSTR(a.as_ptr()),PCWSTR(b.as_ptr()),MOVEFILE_REPLACE_EXISTING|MOVEFILE_WRITE_THROUGH)}.map_err(std::io::Error::other)
 }
 pub fn sorted(&self,g:usize,available:&[PathBuf])->Vec<PathBuf>{
  let set:BTreeSet<_>=available.iter().collect();
  let mut seen=BTreeSet::new();let mut result=Vec::new();
  if let Some(saved)=self.items.get(&g){
   for p in saved{if set.contains(p)&&seen.insert(p.clone()){result.push(p.clone());}}
  }
  for p in available{if seen.insert(p.clone()){result.push(p.clone());}}
  result
 }
}
fn bump<T>(list:&mut [T],index:usize,delta:isize)->Option<usize>{
 let to=index.checked_add_signed(delta)?;
 if index>=list.len()||to>=list.len(){return None;}
 list.swap(index,to);Some(to)
}
#[derive(Clone)]
pub struct Entry{pub name:String,pub path:PathBuf,pub group:usize,pub icon:i32}
struct Editor {
 h:HWND, initial:Order, draft:Order, entries:Vec<Entry>, font:HFONT, title:HFONT, ui_font:HFONT, meta:HFONT,
 group_row:usize,item_row:Option<usize>,wheel_carry:i32,ui:BTreeMap<u16,HWND>,test:bool,
}
thread_local!{static WINDOW:RefCell<Option<Editor>>=const{RefCell::new(None)};}
pub fn filter(msg:&MSG)->bool{
 let h=WINDOW.with_borrow(|o|o.as_ref().map(|s|s.h));
 h.is_some_and(|h|unsafe{IsDialogMessageW(h,msg)}.as_bool())
}
fn make_font(h:HWND,size:i32,weight:i32)->HFONT{
 let mut f=LOGFONTW{lfHeight:-scale(h,size),lfWeight:weight,lfQuality:ANTIALIASED_QUALITY,..Default::default()};
 for(d,v)in f.lfFaceName.iter_mut().zip("Segoe UI".encode_utf16()){*d=v;}
 unsafe{CreateFontIndirectW(&f)}
}
fn control(h:HWND,cls:PCWSTR,txt:&str,id:u16,rect:(i32,i32,i32,i32),style:WINDOW_STYLE,ex:WINDOW_EX_STYLE,f:HFONT)->Option<HWND>{
 let s=|n|scale(h,n);
 let (x,y,w,hgt)=rect;
 let wtext=wide(txt);
 let ctl=unsafe{CreateWindowExW(ex,cls,PCWSTR(wtext.as_ptr()),WS_CHILD|WS_VISIBLE|style,s(x),s(y),s(w),s(hgt),Some(h),Some(HMENU(id as usize as _)),Some(inst()),None)}.ok()?;
 unsafe{SendMessageW(ctl,WM_SETFONT,Some(WPARAM(f.0 as usize)),Some(LPARAM(1)));}Some(ctl)
}
pub fn show(owner:HWND,order:Order,entries:Vec<Entry>,test:bool)->bool{
 if let Some(h)=WINDOW.with_borrow(|o|o.as_ref().map(|e|e.h)){
  if !test{unsafe{let _=SetForegroundWindow(h);}}return true;
 }
 register(CLASS,Some(proc));
 let area=work_area_at(cursor_pos());
 let dpi=unsafe{windows::Win32::UI::HiDpi::GetDpiForSystem()}.max(96) as i32;
 let w=656*dpi/96;let hh=519*dpi/96;
 let x=area.left+((area.right-area.left-w)/2).max(0);let y=area.top+((area.bottom-area.top-hh)/2).max(0);
 let h=unsafe{CreateWindowExW(WS_EX_CONTROLPARENT,CLASS,w!("桌面浮环设置"),WS_OVERLAPPED|WS_CAPTION|WS_SYSMENU,x,y,w,hh,Some(owner),None,Some(inst()),None)}.ok();
 let Some(h)=h else{return false};
 let sw=scale(h,656);let sh=scale(h,519);
 unsafe{let _=SetWindowPos(h,None,area.left+((area.right-area.left-sw)/2).max(0),area.top+((area.bottom-area.top-sh)/2).max(0),sw,sh,SWP_NOZORDER|SWP_NOACTIVATE);}
 let font=make_font(h,TYPE_BODY,400);let title=make_font(h,TYPE_TITLE,600);let ui_font=make_font(h,TYPE_UI,500);let meta=make_font(h,TYPE_META,400);
 unsafe{for (slot,size) in [(ICON_SMALL,GetSystemMetrics(SM_CXSMICON)),(ICON_BIG,GetSystemMetrics(SM_CXICON))]{
  if let Some(icon)=brand(size){SendMessageW(h,WM_SETICON,Some(WPARAM(slot as usize)),Some(LPARAM(icon.0 as isize)));}
 }}
 let mut e=Editor{h,initial:order.clone(),draft:order,entries,font,title,ui_font,meta,group_row:0,item_row:None,wheel_carry:0,ui:BTreeMap::new(),test};
 let mut add=|id,cls,txt,rect,style,ex,f| if let Some(c)=control(h,cls,txt,id,rect,style,ex,f){e.ui.insert(id,c);};
 let n=WINDOW_STYLE(0);let no=WINDOW_EX_STYLE(0);
 add(210,w!("STATIC"),"排列与启动",(69,22,536,34),n,no,title);

 add(212,w!("STATIC"),"分类",(28,79,155,20),n,no,ui_font);
 add(213,w!("STATIC"),"图标",(226,79,319,20),n,no,ui_font);
 let list=WS_TABSTOP|WINDOW_STYLE(LBS_NOTIFY as u32|LBS_NOINTEGRALHEIGHT as u32|LBS_OWNERDRAWFIXED as u32|LBS_HASSTRINGS as u32);
 add(GROUPS,w!("LISTBOX"),"分类",(24,112,178,168),list,no,font);
 add(ITEMS,w!("LISTBOX"),"图标",(222,112,392,248),list,no,font);
 let btn=WS_TABSTOP|WINDOW_STYLE(BS_OWNERDRAW as u32);
 add(LEFT_UP,w!("BUTTON"),"上移分类",(130,76,32,30),btn,no,font);
 add(LEFT_DOWN,w!("BUTTON"),"下移分类",(170,76,32,30),btn,no,font);
 add(RIGHT_UP,w!("BUTTON"),"上移图标",(558,76,32,30),btn,no,font);
 add(RIGHT_DOWN,w!("BUTTON"),"下移图标",(598,76,32,30),btn,no,font);
 add(STARTUP,w!("BUTTON"),"开机自启",(24,373,606,42),btn,no,font);
 add(RESET,w!("BUTTON"),"重置顺序",(24,432,98,34),btn,no,font);
 add(CANCEL,w!("BUTTON"),"取消",(460,432,76,34),btn,no,font);
 add(SAVE,w!("BUTTON"),"应用",(544,432,86,34),btn,no,font);
 for (id,size) in [(GROUPS,42),(ITEMS,35)] {
  if let Some(&c)=e.ui.get(&id){unsafe{SendMessageW(c,LB_SETITEMHEIGHT,Some(WPARAM(0)),Some(LPARAM(scale(h,size) as isize)));}}
 }
 if [GROUPS,ITEMS,SAVE,CANCEL].iter().any(|i|!e.ui.contains_key(i)){
  unsafe{let _=DestroyWindow(h);for f in [font,title,ui_font,meta]{let _=DeleteObject(f.into());}}return false;
 }
 unsafe{let _=SetWindowSubclass(e.ui[&ITEMS],Some(list_proc),4,0);}
 redraw(&e,true);
 WINDOW.with_borrow_mut(|o|*o=Some(e));
 if !test{unsafe{let _=ShowWindow(h,SW_SHOWNORMAL);let _=SetForegroundWindow(h);let _=SetFocus(GetDlgItem(Some(h),GROUPS as i32).ok());}}
 true
}

const TYPE_TITLE:i32=20; const TYPE_BODY:i32=13; const TYPE_UI:i32=12; const TYPE_META:i32=11;
const BASE:u32=0x171C20;
const SURFACE:u32=0x1B2126;
const SELECTION:u32=0x293933;
const PLATE:u32=0x252E34;
const BORDER:u32=0x354047;
const TEXT:u32=0xF1F1EE;
const SECOND:u32=0xA4A8B2;
const SOFT:u32=0x797E8A;
const ACCENT:u32=0xD0E5D6;
const TINT:[u32;4]=[0x8CBED6,0xBAAEC8,0x9FBF9A,0xCCAC82];
fn color(rgb:u32)->COLORREF{COLORREF(((rgb&255)<<16)|(rgb&0xFF00)|((rgb>>16)&255))}
fn fill(dc:HDC,r:RECT,rgb:u32){
 unsafe{let b=CreateSolidBrush(color(rgb));FillRect(dc,&r,b);let _=DeleteObject(b.into());}
}
fn round(dc:HDC,r:RECT,radius:i32,bg:u32,edge:u32){
 unsafe{
  let b=CreateSolidBrush(color(bg));
  let pen=CreatePen(PS_SOLID,1,color(edge));
  let old_b=SelectObject(dc,b.into());let old_p=SelectObject(dc,pen.into());
  let _=RoundRect(dc,r.left,r.top,r.right,r.bottom,radius,radius);
  SelectObject(dc,old_p);SelectObject(dc,old_b);
  let _=DeleteObject(pen.into());let _=DeleteObject(b.into());
 }
}
fn label(dc:HDC,f:HFONT,text:&str,mut r:RECT,rgb:u32,flags:DRAW_TEXT_FORMAT){
 if r.right<=r.left||r.bottom<=r.top{return;}
 let mut utf:Vec<u16>=text.encode_utf16().collect();
 unsafe{let old=SelectObject(dc,f.into());SetBkMode(dc,TRANSPARENT);SetTextColor(dc,color(rgb));DrawTextW(dc,&mut utf,&mut r,flags|DT_NOPREFIX|DT_SINGLELINE|DT_VCENTER);SelectObject(dc,old);}
}
fn caption(id:u16)->&'static str{
 match id{LEFT_UP|RIGHT_UP=>"↑",LEFT_DOWN|RIGHT_DOWN=>"↓",RESET=>"重置顺序",SAVE=>"应用",CANCEL=>"取消",_=>""}
}
fn button_icon(dc:HDC,index:i32,x:i32,y:i32,z:i32,bg:u32){
 let Some(mut dib)=crate::layered::Dib::new(z,z) else{return;};
 unsafe{
  let mem=CreateCompatibleDC(Some(dc));if mem.is_invalid(){return;}
  let old=SelectObject(mem,dib.bmp.into());dib.px().fill(0);
  crate::shell::draw_icon(mem,index,(0,0),z);let _=GdiFlush();
  for p in dib.px(){*p=crate::render::over(0xff000000|bg,*p);}
  let _=BitBlt(dc,x,y,z,z,Some(mem),0,0,SRCCOPY);
  SelectObject(mem,old);let _=DeleteDC(mem);
 }
}
fn draw(e:&Editor,d:&DRAWITEMSTRUCT){
 let id=d.CtlID as u16;
 let s=|v|scale(e.h,v);
 let r=d.rcItem;
 let r2=|l,t,x,y|RECT{left:r.left+s(l),top:r.top+s(t),right:r.right-s(x),bottom:r.bottom-s(y)};
 let select=d.itemState.0 & ODS_SELECTED.0 != 0;
 let focus=d.itemState.0 & ODS_FOCUS.0 != 0;
 let dc=d.hDC;
 if id==GROUPS||id==ITEMS {
  fill(dc,r,SURFACE);
  if d.itemID==u32::MAX{return;}
  let index=d.itemID as usize;
  if select{round(dc,r2(3,2,4,2),s(14),SELECTION,if focus{0x8EA899}else{0x40544B});}
  else if focus{round(dc,r2(3,2,4,2),s(14),SURFACE,0x626A75);}
  if id==GROUPS {
   let Some(&g)=e.draft.groups.get(index) else{return;};
   let mid=(r.top+r.bottom)/2;
   label(dc,e.ui_font,["▦","▱","▷","≡"][g],r2(9,0,149,0),TINT[g],DT_CENTER);
   let _=mid;
   let count=e.entries.iter().filter(|x|x.group==g).count();
   label(dc,e.font,NAMES[g],r2(33,0,31,0),TEXT,DT_LEFT);
   label(dc,e.meta,&count.to_string(),r2(16,0,13,0),if select{ACCENT}else{SECOND},DT_RIGHT);
  } else {
   let g=group(e);
   let paths=ordered(e,g);
   let Some(p)=paths.get(index) else{
    label(dc,e.font,"这个分类还没有图标",r2(13,0,12,0),SECOND,DT_LEFT);return;
   };
   if let Some(item)=e.entries.iter().find(|v|&v.path==p){
    let z=s(20);button_icon(dc,item.icon,r.left+s(13),(r.top+r.bottom-z)/2,z,if select{SELECTION}else{SURFACE});
    label(dc,e.font,&item.name,r2(43,0,48,0),TEXT,DT_LEFT|DT_END_ELLIPSIS);
    label(dc,e.meta,&format!("{:02}",index+1),r2(30,0,14,0),0x8E9A9D,DT_RIGHT);
   }
  }
 }else{
  fill(dc,r,BASE);
  let disabled=d.itemState.0 & ODS_DISABLED.0 != 0;
  if id==STARTUP {
   round(dc,r,s(14),SURFACE,BORDER);
   label(dc,e.font,"开机自启",r2(12,0,90,0),TEXT,DT_LEFT);
   let cx=r.right-s(15);let cy=(r.top+r.bottom)/2;
   let track=RECT{left:cx-s(37),right:cx,top:cy-s(10),bottom:cy+s(10)};
   let on=e.draft.startup;
   round(dc,track,s(20),if on{0x416A56}else{PLATE},if focus{0xB8CBBF}else{BORDER});
   let center=if on{track.right-s(11)}else{track.left+s(11)};
   let knob=RECT{left:center-s(6),right:center+s(6),top:cy-s(6),bottom:cy+s(6)};
   round(dc,knob,s(12),if on{ACCENT}else{SECOND},if on{ACCENT}else{SECOND});
   return;
  }
  let primary=id==SAVE&&!disabled;
  let bg=if primary {if select{0xB5C4B5}else{ACCENT}}else if select{SELECTION}else{PLATE};
  let edge=if focus{0xA4B8A4}else if primary{bg}else{BORDER};
  round(dc,r2(0,0,0,0),s(16),bg,edge);
  label(dc,e.ui_font,caption(id),r2(3,0,3,0),if disabled{SOFT}else if primary{BASE}else{TEXT},DT_CENTER);
 }
}
fn capture_settings(h:HWND){
 use std::io::Write;
 let c=client_rect(h);
 if c.right<300||c.bottom<200{return;}
 let (w,ht)=(c.right,c.bottom);
 let Some(mut f)=crate::layered::Frame::new(w,ht) else{return;};f.target(&f.canvas);
 unsafe{SendMessageW(h,WM_PRINTCLIENT,Some(WPARAM(f.dc().0 as usize)),Some(LPARAM(PRF_CLIENT as isize|PRF_CHILDREN as isize|PRF_ERASEBKGND as isize)));}
 f.sync();
 let pixels=f.canvas.px();
 if !pixels.iter().any(|x|x&0x00ffffff==BASE){return;}
 let mut bytes=Vec::with_capacity(54+pixels.len()*4);
 bytes.extend_from_slice(b"BM");bytes.extend_from_slice(&((54+pixels.len()*4) as u32).to_le_bytes());bytes.extend_from_slice(&[0;4]);
 bytes.extend_from_slice(&54u32.to_le_bytes());bytes.extend_from_slice(&40u32.to_le_bytes());
 bytes.extend_from_slice(&w.to_le_bytes());bytes.extend_from_slice(&(-ht).to_le_bytes());
 bytes.extend_from_slice(&1u16.to_le_bytes());bytes.extend_from_slice(&32u16.to_le_bytes());bytes.extend_from_slice(&[0;24]);
 for p in pixels {let _=bytes.write_all(&(0xff000000|*p).to_le_bytes());}
 let _=fs::write(crate::store::root().join("settings-visual-check.bmp"),&bytes);
}


const WM_APP_UPDATE_SCROLL:u32=WM_APP+66;
fn brand(px:i32)->Option<HICON>{
 unsafe{LoadImageW(Some(inst()),PCWSTR(1 as _),IMAGE_ICON,px,px,LR_SHARED)}.ok().map(|h|HICON(h.0))
}
fn scroll_zone(h:HWND)->RECT{
 let s=|v|scale(h,v);
 RECT{left:s(615),top:s(112),right:s(631),bottom:s(360)}
}
fn scroll_metrics(b:HWND,h:HWND)->(i32,i32,i32){
 let count=(unsafe{SendMessageW(b,LB_GETCOUNT,None,None)}.0 as i32).max(0);
 let height=(unsafe{SendMessageW(b,LB_GETITEMHEIGHT,None,None)}.0 as i32).max(1);
 let visible=(client_rect(b).bottom/height).max(1);
 let top=(unsafe{SendMessageW(b,LB_GETTOPINDEX,None,None)}.0 as i32).max(0);
 let _=h;
 (count,visible,top)
}
fn paint_details(h:HWND,dc:HDC){
 let s=|v|scale(h,v);
 if let Some(icon)=brand(s(34)){
  unsafe{let _=DrawIconEx(dc,s(26),s(22),icon,s(34),s(34),0,None,DI_NORMAL);}
 }
 let r=client_rect(h);
 fill(dc,RECT{left:s(24),top:s(422),right:r.right-s(24),bottom:s(423)},BORDER);
 let Some(b)=unsafe{GetDlgItem(Some(h),ITEMS as i32)}.ok() else{return;};
 let (count,shown,top)=scroll_metrics(b,h);
 let total=(count-shown).max(0);
 if total==0{return;}
 let zone=scroll_zone(h);
 let k=zone.bottom-zone.top;
 let size=(k*shown/count).max(s(28)).min(k);
 let y=zone.top+(k-size)*top.min(total)/total;
 let r=RECT{left:zone.left+s(5),right:zone.left+s(9),top:y,bottom:y+size};
 round(dc,r,s(4),0x54666C,0x54666C);
}
fn scroll_click(h:HWND,at:(i32,i32)){
 let z=scroll_zone(h);
 if at.0<z.left||at.0>=z.right||at.1<z.top||at.1>=z.bottom{return;}
 if let Ok(b)=unsafe{GetDlgItem(Some(h),ITEMS as i32)}{
  let (count,visible,_)=scroll_metrics(b,h);
  let k=(count-visible).max(0);
  let fraction=(at.1-z.top) as f32/(z.bottom-z.top).max(1) as f32;
  unsafe{SendMessageW(b,LB_SETTOPINDEX,Some(WPARAM((fraction*k as f32).round() as usize)),None);}
 }
}
unsafe extern "system" fn list_proc(b:HWND,msg:u32,w:WPARAM,l:LPARAM,id:usize,_:usize)->LRESULT{
 let owner=GetParent(b).ok();
 if msg==WM_MOUSEWHEEL {
  let lines=WINDOW.with(|cell|cell.try_borrow_mut().ok().and_then(|mut e|e.as_mut().map(|s|{
   s.wheel_carry+=wheel(w);let k=s.wheel_carry/120;s.wheel_carry%=120;k
  }))).unwrap_or(0);
  if let Some(h)=owner {
   let (count,visible,top)=scroll_metrics(b,h);
   let next=(top-lines*3).clamp(0,(count-visible).max(0));
   SendMessageW(b,LB_SETTOPINDEX,Some(WPARAM(next as usize)),None);
  }
  return LRESULT(0);
 }
 if msg==WM_NCDESTROY {let _=RemoveWindowSubclass(b,Some(list_proc),id);}
 let result=DefSubclassProc(b,msg,w,l);
 if matches!(msg,LB_SETTOPINDEX|LB_RESETCONTENT|LB_SETCURSEL|WM_KEYDOWN|WM_VSCROLL|WM_LBUTTONUP){
  if let Some(h)=owner {let _=PostMessageW(Some(h),WM_APP_UPDATE_SCROLL,WPARAM(0),LPARAM(0));}
 }
 result
}

fn surfaces()->(HBRUSH,HBRUSH){
 thread_local!{static S: (HBRUSH,HBRUSH)=unsafe{(CreateSolidBrush(color(BASE)),CreateSolidBrush(color(SURFACE)))};}
 S.with(|b|*b)
}
fn group(e:&Editor)->usize{e.draft.groups[e.group_row]}
fn ordered(e:&Editor,g:usize)->Vec<PathBuf>{
 e.draft.sorted(g,&e.entries.iter().filter(|r|r.group==g).map(|r|r.path.clone()).collect::<Vec<_>>())
}
fn list_add(h:HWND,s:&str){
 let text=wide(s);unsafe{SendMessageW(h,LB_ADDSTRING,None,Some(LPARAM(text.as_ptr() as isize)));};
}
fn redraw(e:&Editor,lists:bool){
 let &a=e.ui.get(&GROUPS).unwrap();let &b=e.ui.get(&ITEMS).unwrap();let items=ordered(e,group(e));
 unsafe{
  if lists {
   SendMessageW(a,LB_RESETCONTENT,None,None);for &g in &e.draft.groups{list_add(a,NAMES[g]);}
   SendMessageW(a,LB_SETCURSEL,Some(WPARAM(e.group_row)),None);
   SendMessageW(b,LB_RESETCONTENT,None,None);
   if items.is_empty(){list_add(b,"（这个分类还没有图标）");}
   else{for p in &items{if let Some(r)=e.entries.iter().find(|r|r.path==*p){list_add(b,&r.name);}}}
   SendMessageW(b,LB_SETCURSEL,Some(WPARAM(e.item_row.unwrap_or(usize::MAX))),None);
  }
  for (id,enabled) in [(LEFT_UP,e.group_row>0),(LEFT_DOWN,e.group_row<3),(RIGHT_UP,e.item_row.is_some_and(|i|i>0)),(RIGHT_DOWN,e.item_row.is_some_and(|i|i+1<items.len())),(SAVE,e.draft!=e.initial)]{
   if let Some(&c)=e.ui.get(&id){let _=EnableWindow(c,enabled);}
  }
 }
}
fn row(h:HWND)->Option<usize>{
 let q=unsafe{SendMessageW(h,LB_GETCURSEL,None,None)}.0;
 (q>=0).then_some(q as usize)
}
fn command(id:u16){
 let mut resolved=None;
 WINDOW.with_borrow_mut(|o|if let Some(e)=o.as_mut(){
  if id==SAVE||id==CANCEL{resolved=Some((e.h,e.test,(id==SAVE).then(||(e.draft.clone(),e.initial.startup))));return;}
  let repaint=match id{
   GROUPS=>{e.group_row=row(e.ui[&GROUPS]).unwrap_or(0).min(3);e.item_row=None;true},
   ITEMS=>{e.item_row=row(e.ui[&ITEMS]).filter(|i|*i<ordered(e,group(e)).len());false},
   LEFT_UP|LEFT_DOWN=>{if let Some(pos)=bump(&mut e.draft.groups,e.group_row,if id==LEFT_UP{-1}else{1}){e.group_row=pos;}true},
   RIGHT_UP|RIGHT_DOWN=>{
    let g=group(e);
    if let Some(i)=e.item_row{
     let mut paths=ordered(e,g);
     if let Some(to)=bump(&mut paths,i,if id==RIGHT_UP{-1}else{1}){e.item_row=Some(to);e.draft.items.insert(g,paths);}
    }true
   },
   RESET=>{let startup=e.draft.startup;e.draft=Order{startup,..Order::default()};e.group_row=0;e.item_row=None;true},
   STARTUP=>{e.draft.startup=!e.draft.startup;false},
   _=>return
  };
  redraw(e,repaint);if id==STARTUP{unsafe{let _=InvalidateRect(Some(e.ui[&STARTUP]),None,false);}}
 });
 if let Some((h,test,order))=resolved{
  if let Some((order,old_startup))=order{
   let change=order.startup!=old_startup;
   if !test&&change&&crate::shell::orbit_startup(order.startup,true)!=Some(order.startup){
    let _=msgbox(Some(h),"Windows 没有保存开机自启设置，其他变更也未应用。",MB_OK|MB_ICONWARNING,false);
    return;
   }
   if !test&&order.save_at(&Order::path()).is_err(){
    if change{let _=crate::shell::orbit_startup(old_startup,true);}
    let _=msgbox(Some(h),"未能保存设置。可以再试一次。",MB_OK|MB_ICONWARNING,false);return;
   }
   crate::radial::apply_order(order);
  }
  unsafe{let _=DestroyWindow(h);}
 }
}
unsafe extern "system" fn proc(h:HWND,m:u32,w:WPARAM,l:LPARAM)->LRESULT{
 match m{
  WM_COMMAND=>{
   let id=(w.0&0xffff) as u16;let msg=w.0>>16;
   if id==GROUPS||id==ITEMS {if msg==LBN_SELCHANGE as usize{command(id);}} else if msg==BN_CLICKED as usize{command(id);}
  }
  WM_MEASUREITEM=>{let d=&mut*(l.0 as *mut MEASUREITEMSTRUCT);d.itemHeight=scale(h,36) as u32;return LRESULT(1);}
  WM_DRAWITEM=>{let d=&*(l.0 as *const DRAWITEMSTRUCT);
   WINDOW.with(|cell|if let Ok(v)=cell.try_borrow(){if let Some(e)=v.as_ref(){draw(e,d);}});
   return LRESULT(1);
  }
  WM_ERASEBKGND|WM_PRINTCLIENT=>{let dc=HDC(w.0 as _);let r=client_rect(h);fill(dc,r,BASE);
   let u=|n|scale(h,n);
   paint_details(h,dc);
   if m==WM_PRINTCLIENT{
    WINDOW.with_borrow(|v|if let Some(e)=v.as_ref(){
     for (&id,&ctl) in &e.ui {
      let mut rc=window_rect(ctl);let mut origin=POINT{x:0,y:0};let _=ClientToScreen(h,&mut origin);
      rc.left-=origin.x;rc.right-=origin.x;rc.top-=origin.y;rc.bottom-=origin.y;
      if id>=210{
       let txt=match id{210=>"排列与启动",212=>"分类",_=>"图标"};
       label(dc,if id==210{e.title}else{e.ui_font},txt,rc,if id==211||id==212||id==213{SECOND}else{TEXT},DT_LEFT);
      } else if id==GROUPS||id==ITEMS {
       fill(dc,rc,SURFACE);
       let height=u(if id==GROUPS{42}else{35});
       let entries=if id==GROUPS{4}else{ordered(e,group(e)).len().max(1)};
       for index in 0..entries.min((rc.bottom-rc.top) as usize/height as usize) {
        let y=rc.top+index as i32*height;
        let current=if id==GROUPS{Some(e.group_row)}else{e.item_row};
        let state=if current==Some(index){ODS_SELECTED}else{ODS_FLAGS(0)};
        draw(e,&DRAWITEMSTRUCT{CtlID:id.into(),itemID:index as u32,itemState:state,hDC:dc,rcItem:RECT{top:y,bottom:y+height,..rc},..Default::default()});
       }
      } else {
       let state=if IsWindowEnabled(ctl).as_bool(){ODS_FLAGS(0)}else{ODS_DISABLED};
       draw(e,&DRAWITEMSTRUCT{CtlID:id.into(),itemState:state,hDC:dc,rcItem:rc,..Default::default()});
      }
     }
    });
   }
   return LRESULT(1);
  }
  WM_APP_UPDATE_SCROLL=>{unsafe{let _=InvalidateRect(Some(h),Some(&scroll_zone(h)),true);}return LRESULT(0);}
  WM_LBUTTONDOWN=>{scroll_click(h,xy(l));}
  WM_CTLCOLORLISTBOX=>{SetBkMode(HDC(w.0 as _),TRANSPARENT);return LRESULT(surfaces().1.0 as isize);}
  WM_CTLCOLORSTATIC=>{let dc=HDC(w.0 as _);SetBkMode(dc,TRANSPARENT);let id=GetDlgCtrlID(HWND(l.0 as _));SetTextColor(dc,color(if id==211||id==212||id==213{SECOND}else{TEXT}));return LRESULT(surfaces().0.0 as isize);}
  WM_CLOSE=>{let _=DestroyWindow(h);}
  WM_NCDESTROY=>{if let Some(e)=WINDOW.with_borrow_mut(Option::take){for f in [e.font,e.title,e.ui_font,e.meta]{let _=DeleteObject(f.into());}}return DefWindowProcW(h,m,w,l);}
  _=>return DefWindowProcW(h,m,w,l)
 }
 LRESULT(0)
}
pub fn smoke(owner:HWND,entries:Vec<Entry>)->bool{
 if !show(owner,Order::default(),entries,true){return false;}
 if let Some(h)=WINDOW.with_borrow(|o|o.as_ref().map(|e|e.h)){capture_settings(h);}
 let initial=WINDOW.with_borrow(|o|ordered(o.as_ref().unwrap(),0));
 let list=WINDOW.with_borrow(|o|o.as_ref().unwrap().ui[&ITEMS]);
 unsafe{SendMessageW(list,WM_MOUSEWHEEL,Some(WPARAM(((-120i16) as u16 as usize)<<16)),None);}
 let wheel_ok=unsafe{SendMessageW(list,LB_GETTOPINDEX,None,None)}.0>0;
 unsafe{SendMessageW(list,LB_SETTOPINDEX,Some(WPARAM(0)),None);}
 if initial.len()<2{command(CANCEL);return false;}
 WINDOW.with_borrow_mut(|o|{
  let e=o.as_mut().unwrap();e.item_row=Some(0);redraw(e,false);
 });
 command(RIGHT_DOWN);command(LEFT_DOWN);
 let reordered=WINDOW.with_borrow(|o|{
  let e=o.as_ref().unwrap();
  e.draft.groups==[1,0,2,3]&&ordered(e,0)[0]==initial[1]&&ordered(e,0)[1]==initial[0]
 });
 command(STARTUP);
 let startup_changed=WINDOW.with_borrow(|o|!o.as_ref().unwrap().draft.startup);
 command(STARTUP);
 command(RESET);
 let reset=WINDOW.with_borrow(|o|o.as_ref().unwrap().draft==Order::default());
 command(CANCEL);
 wheel_ok&&reordered&&startup_changed&&reset&&WINDOW.with_borrow(Option::is_none)
}
#[cfg(test)]
mod tests{
 use super::*;
 #[test]fn ordering_survives_removals_and_appends_new_files(){
  let p=|v:&str|PathBuf::from(v);
  let mut o=Order::default();
  o.items.insert(0,vec![p("C"),p("B"),p("B"),p("missing")]);
  let o=o.clean();assert_eq!(o.sorted(0,&[p("A"),p("B"),p("C")]),vec![p("C"),p("B"),p("A")]);
  let mut categories=o.groups;assert!(bump(&mut categories,0,-1).is_none());assert_eq!(bump(&mut categories,3,-1),Some(2));
  let bytes=serde_json::to_vec(&o).unwrap();assert_eq!(o,serde_json::from_slice::<Order>(&bytes).unwrap());
  let path=std::env::temp_dir().join(format!("orbit-order-test-{}.json",std::process::id()));
  o.save_at(&path).unwrap();Order::default().save_at(&path).unwrap();
  let result=fs::read(&path).unwrap();let _=fs::remove_file(&path);
  assert_eq!(serde_json::from_slice::<Order>(&result).unwrap(),Order::default());
 }
}
