#include <shellapi.h>

// Work from rcMonitor. rcWork already excludes our last reservation.
#define BAR_NOTIFY (WM_APP + 1)
static UINT taskbar_created;
static bool registered, positioning, other_fullscreen;
static RECT reservation;
static UINT reserved_edge;
static void release_bar(void){
    if (!registered) return;
    registered=false;
    APPBARDATA bar={.cbSize=sizeof(bar),.hWnd=window};
    SHAppBarMessage(ABM_REMOVE,&bar);
    SetRectEmpty(&reservation);
}
static void bar_event(UINT event){
    if(registered && !positioning){
        APPBARDATA bar={.cbSize=sizeof(bar),.hWnd=window};
        SHAppBarMessage(event,&bar);
    }
}
static void thickness(APPBARDATA *bar,int size){
    switch(bar->uEdge){
    case ABE_LEFT: bar->rc.right=bar->rc.left+size; break;
    case ABE_TOP: bar->rc.bottom=bar->rc.top+size; break;
    case ABE_RIGHT: bar->rc.left=bar->rc.right-size; break;
    case ABE_BOTTOM: bar->rc.top=bar->rc.bottom-size; break;
    }
}
static RECT reserve_bar(RECT monitor,UINT edge,int size){
    APPBARDATA bar={.cbSize=sizeof(bar),.hWnd=window,.uCallbackMessage=BAR_NOTIFY,
                    .uEdge=edge,.rc=monitor};
    if(!registered) registered=SHAppBarMessage(ABM_NEW,&bar)!=0;
    thickness(&bar,size);
    if(!registered){
        lstrcpyW(status,L"Windows could not reserve dock space");
        return bar.rc;
    }
    SHAppBarMessage(ABM_QUERYPOS,&bar);
    thickness(&bar,size);
    if(reserved_edge!=edge || !EqualRect(&reservation,&bar.rc)){
        SHAppBarMessage(ABM_SETPOS,&bar);
        reservation=bar.rc;
        reserved_edge=edge;
    }
    return reservation;
}
