#define UNICODE
#define _WIN32_WINNT 0x0A00
#include <windows.h>
#include <windowsx.h>
#include <dwmapi.h>
#include <stdbool.h>
#include <stdio.h>
#include "input.h"

extern void refresh(void*);
extern bool tick(void*);
extern bool focus(void*,LPCWSTR,int,LPCWSTR,int);

extern bool activate(void*,int);
extern bool contact(void*,UINT,UINT,int,int,DWORD);

enum { EDGE, WIDTH, HEIGHT, COLS, VIEW, TILE_SIZE, GLOBAL_VIEW, GLOBAL_SIZE, PAD_SIZE, PAD_EDGE, TRAIL, FULL, FOLLOW, OPT_COUNT };
enum { NAV, GLOBAL, HEADER, TILE, HEADING, OPTION, NOTE };
enum { GRID, COMPACT, DETAIL, TEXT_ONLY };
enum { PAD=-2, NONE=-1 };
typedef struct {
    int section,level;
    WCHAR glyph[2],name[120],hint[160];
    bool active;
    RECT rect;
} Item;
static Item *items;
static int count,capacity,cfg[OPT_COUNT];
static WCHAR target[64],status[240];
static void *state;
static HWND window;
static HWND preferences;
#include "editor.h"
#include "appbar.h"
static int pressed=NONE,hover=NONE;
static RECT pad,clip[2],nav,header;
static int scroll[2],limit[2],width,height;
static HFONT title,body,small,symbol,large;
static COLORREF bg,surface,ink,muted,accent,over,selected,border,highlight;
static HMONITOR display,primary;
static bool flat,full;
static DWORD touch_id,hover_time;
static POINT origin;
static int drag,initial;
static bool moved,using_pad;
static struct {POINT p; DWORD ms;} trail[64];
static unsigned trail_index;
static WCHAR tip[256];

void alert(LPCWSTR text) { MessageBoxW(NULL,text,L"Macro Deck",MB_ICONERROR); }
void options(int *args,LPCWSTR name,LPCWSTR message) {
    memcpy(cfg,args,sizeof(cfg));
    lstrcpynW(target,name,ARRAYSIZE(target));
    lstrcpynW(status,message,ARRAYSIZE(status));
}
void add_item(int section,int level,WCHAR icon,LPCWSTR label,LPCWSTR hint,bool active) {
    if (count==capacity) {
        int n=capacity?capacity*2:64;
        Item *buf=realloc(items,n*sizeof(Item));
        if (!buf) return;
        capacity=n; items=buf;
    }
    Item *i=&items[count++];
    *i=(Item){.section=section,.level=level,.glyph={icon,0},.active=active};
    lstrcpynW(i->name,label,ARRAYSIZE(i->name));
    lstrcpynW(i->hint,hint,ARRAYSIZE(i->hint));
}
static void theme(void) {
    DWORD light=1,bytes=sizeof(light);
    RegGetValueW(HKEY_CURRENT_USER,L"Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize",
        L"AppsUseLightTheme",RRF_RT_REG_DWORD,NULL,&light,&bytes);
    HIGHCONTRASTW hc={.cbSize=sizeof(hc)};
    SystemParametersInfoW(SPI_GETHIGHCONTRAST,sizeof(hc),&hc,0);
    BOOL contrast=hc.dwFlags&HCF_HIGHCONTRASTON,dark=!light;
    DwmSetWindowAttribute(window,20,&dark,sizeof(dark));
    int corner=2;
    DwmSetWindowAttribute(window,33,&corner,sizeof(corner));
    bg=light?RGB(243,243,243):RGB(32,32,32);
    surface=light?RGB(253,253,253):RGB(47,47,47);
    ink=light?RGB(26,26,26):RGB(248,248,248);
    muted=light?RGB(89,89,89):RGB(197,197,197);
    border=light?RGB(221,221,221):RGB(63,63,63);
    accent=light?RGB(0,95,184):RGB(96,205,255);
    over=light?RGB(232,232,232):RGB(62,62,62);
    selected=light?RGB(218,236,255):RGB(36,65,84);
    highlight=accent;
    if (contrast) {
        bg=surface=GetSysColor(COLOR_WINDOW); ink=muted=border=accent=GetSysColor(COLOR_WINDOWTEXT);
        selected=over=GetSysColor(COLOR_HIGHLIGHT);highlight=GetSysColor(COLOR_HIGHLIGHTTEXT);
    }
    InvalidateRect(window,NULL,FALSE);
}
static BOOL CALLBACK monitors(HMONITOR m,HDC dc,LPRECT r,LPARAM data) {
    (void)dc;(void)r;(void)data;
    MONITORINFOEXW info={.cbSize=sizeof(info)};
    if(GetMonitorInfoW(m,(MONITORINFO*)&info)){

        if(!wcscmp(info.szDevice,target)) display=m;
    }
    return TRUE;
}
static HMONITOR choose_display(void){
    primary=MonitorFromPoint((POINT){0,0},MONITOR_DEFAULTTOPRIMARY);
    display=primary;
    if (cfg[FOLLOW]) display=MonitorFromWindow(GetForegroundWindow(),MONITOR_DEFAULTTOPRIMARY);
    else if (target[0]) EnumDisplayMonitors(NULL,NULL,monitors,0);
    return display;
}
static int group(Item *i){return i->section==GLOBAL?0:i->section>=TILE?1:-1;}
static int view(Item *i){return cfg[i->section==GLOBAL?GLOBAL_VIEW:VIEW];}
static RECT box(int x,int y,int w,int h){return (RECT){x,y,x+w,y+h};}
static int span(RECT r){return r.right-r.left;}
static int tall(RECT r){return r.bottom-r.top;}

// Expanded child panels are inserted after the opening row.
static int rows(int g,RECT bounds) {
    int y=bounds.top,col=0,bottom=y,prev=-1;
    // The Rust model emits a depth-first tree. Keep the final siblings of
    // an expanded tile on its row even though they follow the child subtree.
    for(int k=0;k<count;k++) if(group(&items[k])==g) SetRectEmpty(&items[k].rect);
    for(int k=0;k<count;k++){
        Item *i=&items[k];
        if(group(i)!=g) continue;
        if(i->section==TILE && !IsRectEmpty(&i->rect)) continue;
        int inset=min(2,i->level)*9,x=bounds.left+inset,w=span(bounds)-inset;
        if(prev!=i->level || i->section>=HEADING){col=0;y=bottom;}
        prev=i->level;
        int mode=view(i),size=cfg[g?TILE_SIZE:GLOBAL_SIZE],cols=1,h;
        if(i->section>=HEADING) h=i->section==OPTION?38:23;
        else if(mode>=DETAIL){
            cols=max(1,(w+6)/(mode==DETAIL?240:138));h=mode==DETAIL?52:42;
        }else{
            int wanted=size?size:g?(full?128:68):44;
            cols=max(1,(w+6)/(wanted+6));
            if(g && !size && full)cols=max(1,(w+133)/134);
            if(g && !size && !flat && !full) cols=min(cfg[COLS],max(1,(w+6)/48));
            h=size?min(w,size):min(128,(w+6)/cols-6);
        }
        int cell=mode<=COMPACT && i->section<HEADING?h:(w+6)/cols-6;
        i->rect=box(x+col*(cell+6),y,cell,h);
        bottom=y+h+6;
        col++;
        if(i->active && k+1<count && items[k+1].section==HEADING && i->section==TILE){
            int next=k+1;
            while(next<count && items[next].level>i->level)next++;
            while(col<cols && next<count && items[next].section==TILE && items[next].level==i->level){
                items[next++].rect=box(x+col*(cell+6),y,cell,h);
                col++;
            }
        }
        if(col>=cols){col=0;y=bottom;}
    }
    return max(0,bottom-bounds.top-6);
}
static void layout(void){
    if(positioning) return;
    positioning=true;
    MONITORINFO mi={.cbSize=sizeof(mi)};
    GetMonitorInfoW(choose_display(),&mi);
    full=cfg[FULL]!=0;
    flat=!full && cfg[EDGE]%2;
    RECT r=mi.rcMonitor;
    if(full){
        release_bar();
        other_fullscreen=false;
    }else{
        const UINT edges[]={ABE_RIGHT,ABE_BOTTOM,ABE_LEFT,ABE_TOP};
        int size=flat?min(max(cfg[HEIGHT],200),tall(r)*2/3):min(max(cfg[WIDTH],232),span(r)*2/3);
        r=reserve_bar(r,edges[cfg[EDGE]],size);
    }
    int w=span(r),h=tall(r);
    RECT prev;
    GetWindowRect(window,&prev);
    if(!EqualRect(&prev,&r)){
        width=w;height=h;
        SetWindowPos(window,other_fullscreen?HWND_BOTTOM:HWND_TOPMOST,r.left,r.top,w,h,SWP_NOACTIVATE);
        SetWindowRgn(window,full?NULL:CreateRoundRectRgn(0,0,w+1,h+1,18,18),TRUE);
    }
    positioning=false;
    RECT content={12,12,width-12,height-30};
    RECT globals=content;
    if(flat){
        globals.right=min(width/3,300);
        content.left=globals.right+20;
    }
    nav=box(globals.left,globals.top,span(globals),34);
    int end=0;
    while(end<count && items[end].section==NAV)end++;
    for(int k=0;k<end;k++)
        items[k].rect=box(k<end-3?nav.left+38*k:nav.right-(end-k)*38+4,nav.top,34,34);
    globals.top=nav.bottom+16;
    clip[0]=globals;
    int natural=rows(0,globals);
    clip[0].bottom=globals.top+min(natural,flat?tall(globals):height/4);
    if(!flat)content.top=clip[0].bottom+8;
    SetRectEmpty(&pad);
    if(cfg[PAD_SIZE]){
        int edge=cfg[PAD_EDGE];
        if(flat)edge=cfg[PAD_EDGE]==2?2:0;
        pad=content;
        if(edge%2){
            int h=min(full?max(height/4,cfg[PAD_SIZE]):cfg[PAD_SIZE],max(54,tall(content)/2));
            if(edge==1){pad.top=pad.bottom-h;content.bottom=pad.top-10;}
            else{pad.bottom=pad.top+h;content.top=pad.bottom+10;}
        }else{
            int w=min(max(cfg[PAD_SIZE],flat?width/5:70),max(48,span(content)-176));
            if(edge==0){pad.left=pad.right-w;content.right=pad.left-10;}
            else{pad.right=pad.left+w;content.left=pad.right+10;}
        }
    }
    header=box(content.left,content.top,span(content),34);
    int j=0;
    for(int k=0;k<count;k++) if(items[k].section==HEADER){
        items[k].rect=j?box(header.right-34*(4-j)+2,header.top,32,32):box(header.left,header.top,span(header)-104,32);
        j++;
    }
    content.top=header.bottom+8;
    clip[1]=content;
    limit[0]=max(0,natural-tall(clip[0]));
    limit[1]=max(0,rows(1,content)-tall(content));
    for(int g=0;g<2;g++)scroll[g]=min(scroll[g],limit[g]);
}
static RECT visible(Item *i){
    RECT r=i->rect;int g=group(i);
    if(g>=0)OffsetRect(&r,0,-scroll[g]);
    return r;
}
static int hit(POINT p){
    if(PtInRect(&pad,p))return PAD;
    for(int k=0;k<count;k++){
        Item *i=&items[k];int g=group(i);
        if(g>=0&&!PtInRect(&clip[g],p))continue;
        RECT r=visible(i);
        if(i->section!=NOTE && i->section!=HEADING && PtInRect(&r,p))return k;
    }
    return NONE;
}
static void rounded(HDC dc,RECT r,COLORREF color,COLORREF line,int radius){
    SetDCBrushColor(dc,color);SetDCPenColor(dc,line);
    RoundRect(dc,r.left,r.top,r.right,r.bottom,radius,radius);
}
static void label(HDC dc,RECT r,HFONT font,COLORREF color,LPCWSTR s,UINT align){
    SelectObject(dc,font);SetTextColor(dc,color);
    DrawTextW(dc,s,-1,&r,align|DT_VCENTER|DT_SINGLELINE|DT_END_ELLIPSIS|DT_NOPREFIX);
}
static void icon_label(HDC dc,RECT r,HFONT font,COLORREF color,Item *i){
    if(i->glyph[0]!=0xe782){
        label(dc,r,font,color,i->glyph,DT_CENTER);
        return;
    }
    int size=font==large?10:7;
    int x=(r.left+r.right)/2-size-1,y=(r.top+r.bottom)/2-size-1;
    COLORREF fill=color==ink?accent:color;
    for(int j=0;j<4;j++)rounded(dc,box(x+(j%2)*(size+2),y+(j/2)*(size+2),size,size),fill,fill,1);
}
static void draw_item(HDC dc,int k){
    Item *i=&items[k]; RECT r=visible(i);
    int g=group(i),sec=i->section,mode=view(i);
    if(g>=0 && (r.top>=clip[g].bottom||r.bottom<=clip[g].top))return;
    if(sec==HEADING||sec==NOTE){
        label(dc,r,sec==HEADING?title:small,sec==HEADING?accent:ink,i->name,DT_LEFT);return;
    }
    bool hot=hover==k||pressed==k;
    COLORREF fill=pressed==k||i->active?selected:hot?over:i->level?selected:sec==NAV||sec==HEADER?bg:surface;
    COLORREF fg=hot||i->active?highlight:ink;
    rounded(dc,r,fill,i->active?accent:g<0?fill:border,12);
    if(sec==HEADER && r.left==header.left){
        RECT arrow=r;arrow.left=r.right-24;r.right-=24;r.left+=5;
        label(dc,r,title,ink,i->name,DT_LEFT);label(dc,arrow,symbol,muted,i->glyph,DT_CENTER);
    }else if(g<0)icon_label(dc,r,symbol,fg,i);
    else if(sec==OPTION){
        r.left+=10;r.right-=10;
        if(i->glyph[0]){label(dc,r,symbol,accent,i->glyph,DT_LEFT);r.left+=28;}
        RECT value=r;
        if(i->hint[0]){value.left+=(span(r)*52)/100;r.right=value.left-2;}
        label(dc,r,body,fg,i->name,DT_LEFT);
        label(dc,value,small,accent,i->hint,DT_RIGHT);
    }else if(mode==TEXT_ONLY)label(dc,r,body,fg,i->name,DT_CENTER);
    else if(mode==DETAIL){
        RECT name=r;r.left+=12;
        icon_label(dc,box(r.left,r.top,20,tall(r)),symbol,accent,i);
        name.left+=42;name.right-=6;
        RECT sub=name;
        if(i->hint[0]){name.bottom-=18;sub.top+=20;label(dc,sub,small,muted,i->hint,DT_LEFT);}
        label(dc,name,body,fg,i->name,DT_LEFT);
    }else{
        RECT icon=r;
        if(mode==COMPACT){
            int line=min(20,tall(r)/3+2);icon.bottom-=line-2;
            RECT caption=r;caption.top=r.bottom-line-4;caption.left+=2;caption.right-=2;
            if(tall(r)>=70 && lstrlenW(i->name)>11){
                caption.top=r.bottom-32;icon.bottom=r.bottom-31;
                SelectObject(dc,small);SetTextColor(dc,fg);
                DrawTextW(dc,i->name,-1,&caption,DT_CENTER|DT_WORDBREAK|DT_NOPREFIX|DT_END_ELLIPSIS);
            }else label(dc,caption,full&&tall(r)>90?body:small,fg,i->name,DT_CENTER);
        }
        icon_label(dc,icon,tall(icon)>=46?large:symbol,i->active?highlight:fg,i);
    }
}
static void paint(HWND w){
    PAINTSTRUCT ps;HDC out=BeginPaint(w,&ps);
    HDC dc=CreateCompatibleDC(out); HBITMAP image=CreateCompatibleBitmap(out,width,height);
    HGDIOBJ old=SelectObject(dc,image);
    SelectObject(dc,GetStockObject(DC_BRUSH));SelectObject(dc,GetStockObject(DC_PEN));SetBkMode(dc,TRANSPARENT);
    rounded(dc,box(0,0,width,height),bg,border,1);
    rounded(dc,box(nav.left,nav.bottom+7,span(nav),1),border,border,1);
    if(flat)rounded(dc,box(nav.right+9,10,1,height-36),border,border,1);
    for(int g=-1;g<=1;g++){
        int saved=SaveDC(dc);
        if(g>=0)IntersectClipRect(dc,clip[g].left,clip[g].top,clip[g].right,clip[g].bottom);
        for(int k=0;k<count;k++)if(group(&items[k])==g)draw_item(dc,k);
        RestoreDC(dc,saved);
        if(g>=0&&limit[g]){
            int h=tall(clip[g]);int bar=max(12,h*h/(h+limit[g]));
            rounded(dc,box(clip[g].right+4,clip[g].top+scroll[g]*(h-bar)/limit[g],3,bar),muted,muted,3);
        }
    }
    if(!IsRectEmpty(&pad)){
        rounded(dc,pad,surface,border,16);
        RECT r=pad;r.bottom-=22;
        label(dc,r,large,muted,L"\ue7c9",DT_CENTER);
        r=pad;r.top+=30;label(dc,r,small,muted,L"Trackpad",DT_CENTER);
        if(cfg[TRAIL])for(int k=0;k<64;k++){
            DWORD age=GetTickCount()-trail[k].ms;
            if(age<320 && PtInRect(&pad,trail[k].p)){
                int rad=7-age/50;
                rounded(dc,box(trail[k].p.x-rad,trail[k].p.y-rad,rad*2,rad*2),accent,accent,rad*2);
            }
        }
    }
    LPCWSTR footer=status[0]?status:L"Macro Deck";
    if(hover>=0 && hover<count && (!status[0] || (hover_time && GetTickCount()-hover_time>500))){
        Item *i=&items[hover];
        lstrcpynW(tip,i->name,120);if(i->hint[0]){lstrcatW(tip,L"  ·  ");lstrcpynW(tip+lstrlenW(tip),i->hint,120);}
        footer=tip;
    }
    label(dc,box(10,height-28,width-20,25),small,muted,footer,DT_CENTER);
    BitBlt(out,0,0,width,height,dc,0,0,SRCCOPY);
    SelectObject(dc,old);DeleteObject(image);DeleteDC(dc);EndPaint(w,&ps);
}
static void rebuild(bool reset){
    count=0;hover=pressed=NONE;
    if(reset)scroll[1]=0;
    refresh(state);layout();
    InvalidateRect(window,NULL,FALSE);
}
static void poll_focus(void){
    HWND w=GetForegroundWindow();
    if(!w||w==window||pressed!=NONE||using_pad)return;
    DWORD pid;
    GetWindowThreadProcessId(w,&pid);
    HANDLE proc=OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION,FALSE,pid);
    WCHAR path[2048]=L"",caption[512]=L"";
    DWORD size=ARRAYSIZE(path);
    if(proc){
        QueryFullProcessImageNameW(proc,0,path,&size);
        CloseHandle(proc);
    }
    WCHAR *name=wcsrchr(path,L'\\');name=name?name+1:path;
    // Explorer also owns the desktop and taskbar. Only folder windows
    // should advertise explorer.exe to the folder shortcut profile.
    if(!lstrcmpiW(name,L"explorer.exe")){
        WCHAR cls[128]=L"";
        GetClassNameW(w,cls,ARRAYSIZE(cls));
        if(lstrcmpiW(cls,L"CabinetWClass") && lstrcmpiW(cls,L"ExploreWClass")) name=L"";
    }
    int n=GetWindowTextW(w,caption,ARRAYSIZE(caption));
    HMONITOR before=display;
    if(focus(state,name,lstrlenW(name),caption,n)) rebuild(true);
    else if(cfg[FOLLOW]&&before!=choose_display()){layout();InvalidateRect(window,NULL,FALSE);}
}
static HFONT font(int size,int weight,LPCWSTR face);
#include "settings.h"
static void click(int k){
    if(k<0||k>=count)return;
    bool reset=items[k].section==NAV||items[k].section==HEADER||items[k].section==GLOBAL;
    if(activate(state,k)){release_bar();DestroyWindow(window);return;}
    rebuild(reset);
    hover_time=0;
    if(k<count && items[k].active && items[k].section==TILE && k+1<count && items[k+1].section==HEADING){
        scroll[1]=min(limit[1],max(0,(int)(items[k].rect.top-clip[1].top)));
    }
}
static void cancel(void){
    using_pad=false;pressed=NONE;touch_id=0;
    contact(state,0,0,0,0,0);
}
static void touch(UINT msg,POINTER_INFO t){
    POINT p=t.ptPixelLocation;
    ScreenToClient(window,&p);
    if(t.pointerFlags&POINTER_FLAG_CANCELED){cancel();return;}
    int k=hit(p);
    bool down=msg==WM_POINTERDOWN,up=msg==WM_POINTERUP;
    if(down && (t.pointerFlags&POINTER_FLAG_PRIMARY)){
        touch_id=t.pointerId;
        pressed=k;origin=p;moved=false;
        drag=PtInRect(&clip[1],p)?1:PtInRect(&clip[0],p)?0:-1;
        if(drag>=0)initial=scroll[drag];
        using_pad=k==PAD;
    }
    if(using_pad){
        if(!down || k==PAD){
            using_pad=contact(state,down?1:up?3:2,t.pointerId,p.x,p.y,t.dwTime);
            int i=trail_index++%64;trail[i].p=p;trail[i].ms=GetTickCount();
        }
        if(up && t.pointerId==touch_id){pressed=NONE;touch_id=0;}

        return;
    }
    if(down && t.pointerId!=touch_id){cancel();return;}
    if(t.pointerId!=touch_id)return;
    if(drag>=0 && abs(p.y-origin.y)>8)moved=true;
    if(moved)scroll[drag]=max(0,min(limit[drag],initial+origin.y-p.y));
    if(up){
        int button=pressed;pressed=NONE;touch_id=0;
        if(!moved && k==button)click(k);
    }
}
static LRESULT CALLBACK proc(HWND w,UINT msg,WPARAM wp,LPARAM lp){
    if(taskbar_created && msg==taskbar_created){
        registered=false;SetRectEmpty(&reservation);SetTimer(w,4,150,NULL);return 0;
    }
    if(msg==BAR_NOTIFY && registered && !positioning){
        if(wp==ABN_POSCHANGED)SetTimer(w,4,70,NULL);
        if(wp==ABN_FULLSCREENAPP){
            other_fullscreen=lp!=0;
            SetWindowPos(w,other_fullscreen?HWND_BOTTOM:HWND_TOPMOST,0,0,0,0,SWP_NOMOVE|SWP_NOSIZE|SWP_NOACTIVATE);
        }
        return 0;
    }
    if(msg==WM_ACTIVATE)bar_event(ABM_ACTIVATE);
    if(msg==WM_WINDOWPOSCHANGED)bar_event(ABM_WINDOWPOSCHANGED);
    if(modal && msg!=WM_PAINT)return DefWindowProcW(w,msg,wp,lp);
    POINT p={GET_X_LPARAM(lp),GET_Y_LPARAM(lp)};
    switch(msg){
    case WM_NCHITTEST:return HTCLIENT;
    case WM_MOUSEACTIVATE:return MA_NOACTIVATE;
    case WM_POINTERACTIVATE:return PA_NOACTIVATE;
    case WM_POINTERDOWN:case WM_POINTERUPDATE:case WM_POINTERUP:{
        POINTER_INFO t;
        if(!GetPointerInfo(GET_POINTERID_WPARAM(wp),&t)){cancel();return 0;}
        if(t.pointerType!=PT_TOUCH)break;
        touch(msg,t);
        if(IsWindow(w))InvalidateRect(w,NULL,FALSE);
        return 0;
    }
    case WM_POINTERCAPTURECHANGED:if(touch_id==GET_POINTERID_WPARAM(wp))cancel();return 0;
    case WM_MOUSEMOVE:{
        int k=hit(p);
        if(k!=hover){
            hover=k;hover_time=GetTickCount();
            TRACKMOUSEEVENT track={sizeof(track),TME_LEAVE,w,0};
            TrackMouseEvent(&track);
            SetTimer(w,3,510,NULL);InvalidateRect(w,NULL,FALSE);
        }return 0;
    }
    case WM_MOUSELEAVE:hover=NONE;InvalidateRect(w,NULL,FALSE);return 0;
    case WM_MOUSEWHEEL:{
        ScreenToClient(w,&p);
        int g=PtInRect(&clip[0],p)?0:1;
        scroll[g]=max(0,min(limit[g],scroll[g]-GET_WHEEL_DELTA_WPARAM(wp)/2));
        hover=NONE;InvalidateRect(w,NULL,FALSE);return 0;
    }
    case WM_LBUTTONDOWN:pressed=hit(p);SetCapture(w);InvalidateRect(w,NULL,FALSE);return 0;
    case WM_LBUTTONUP:{
        int k=pressed;pressed=NONE;ReleaseCapture();
        if(k==hit(p))click(k);
        if(IsWindow(w))InvalidateRect(w,NULL,FALSE);
        return 0;
    }
    case WM_CANCELMODE:case WM_CAPTURECHANGED:if(pressed!=NONE)cancel();break;
    case WM_SETTINGCHANGE:case WM_THEMECHANGED:case WM_SYSCOLORCHANGE:
        if(window){theme();SetTimer(w,4,100,NULL);}return 0;
    case WM_DISPLAYCHANGE:if(window){rebuild(false);}return 0;
    case WM_TIMER:
        if(wp==4){KillTimer(w,4);layout();InvalidateRect(w,NULL,FALSE);}
        if(wp==1)poll_focus();
        if(wp==2){
            if(tick(state))rebuild(false);
            contact(state,4,0,0,0,GetTickCount());
            if(cfg[TRAIL]&&trail_index && GetTickCount()-trail[(trail_index-1)%64].ms<390)InvalidateRect(w,&pad,FALSE);
        }
        if(wp==3){KillTimer(w,3);InvalidateRect(w,NULL,FALSE);}
        return 0;
    case WM_PAINT:paint(w);return 0;
    case WM_DESTROY:release_bar();PostQuitMessage(0);return 0;
    }
    return DefWindowProcW(w,msg,wp,lp);
}
static HFONT font(int size,int weight,LPCWSTR face){
    return CreateFontW(-size,0,0,0,weight,0,0,0,DEFAULT_CHARSET,0,0,CLEARTYPE_QUALITY,0,face);
}
int run_dock(void *app){
    state=app;
    taskbar_created=RegisterWindowMessageW(L"TaskbarCreated");
    HINSTANCE instance=GetModuleHandleW(NULL);
    WNDCLASSW cls={.lpfnWndProc=proc,.hInstance=instance,.hCursor=LoadCursorW(NULL,IDC_ARROW),.lpszClassName=L"MacroDeckDock"};
    if(!RegisterClassW(&cls))return 1;
    title=font(15,600,L"Segoe UI");body=font(14,400,L"Segoe UI");small=font(12,400,L"Segoe UI");
    symbol=font(16,400,L"Segoe Fluent Icons");large=font(24,400,L"Segoe Fluent Icons");
    window=CreateWindowExW(WS_EX_NOACTIVATE|WS_EX_TOPMOST|WS_EX_TOOLWINDOW,cls.lpszClassName,L"Macro Deck",WS_POPUP,0,0,1,1,NULL,NULL,instance,NULL);
    if(!window)return 1;
    theme();rebuild(true);poll_focus();
    SetTimer(window,1,300,NULL);SetTimer(window,2,25,NULL);
    ShowWindow(window,SW_SHOWNOACTIVATE);
    MSG msg;int result;
    while((result=GetMessageW(&msg,NULL,0,0))>0){TranslateMessage(&msg);DispatchMessageW(&msg);}
    DeleteObject(title);DeleteObject(body);DeleteObject(small);DeleteObject(symbol);DeleteObject(large);free(items);
    return result<0;
}
