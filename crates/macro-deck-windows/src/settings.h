// The controls below borrow their strings only for the duration of a call.
// The Rust side owns the draft and validates it before applying any changes.
static HFONT heading_font;
static bool updating;
static int current_page;
static HBRUSH pane_brush;
extern bool settings_event(void *draft,int event,int value);

enum { LABEL, HEADING_LABEL, FIELD, CHOICE, CHECK, BUTTON, LIST };
static HWND control(int kind,int id,int x,int y,int width,int height,LPCWSTR title){
    RECT r={x,y,x+width,y+height};
    MapDialogRect(preferences,&r);
    LPCWSTR name=L"STATIC";
    DWORD style=WS_CHILD|WS_VISIBLE;
    DWORD ex=0;
    if(kind>=FIELD)style|=WS_TABSTOP;
    switch(kind){
    case FIELD:name=L"EDIT";style|=ES_AUTOHSCROLL;ex=WS_EX_CLIENTEDGE;break;
    case CHOICE:name=L"COMBOBOX";style|=CBS_DROPDOWNLIST|WS_VSCROLL;break;
    case CHECK:name=L"BUTTON";style|=BS_AUTOCHECKBOX;break;
    case BUTTON:name=L"BUTTON";style|=BS_PUSHBUTTON;break;
    case LIST:name=L"LISTBOX";style|=LBS_NOTIFY|LBS_NOINTEGRALHEIGHT|WS_VSCROLL;ex=WS_EX_CLIENTEDGE;break;
    default:style|=SS_NOPREFIX;break;
    }
    HWND child=CreateWindowExW(ex,name,title,style,r.left,r.top,r.right-r.left,r.bottom-r.top,
        preferences,(HMENU)(INT_PTR)id,GetModuleHandleW(NULL),NULL);
    SendMessageW(child,WM_SETFONT,(WPARAM)(kind==HEADING_LABEL?heading_font:body),TRUE);
    return child;
}
void pref_control(int kind,int id,int x,int y,int width,int height,LPCWSTR title,int selected){
    HWND w=control(kind,id,x,y,width,height,title);
    if(kind==CHECK)SendMessageW(w,BM_SETCHECK,selected,0);
}
void pref_entry(int id,LPCWSTR text,bool selected){
    HWND w=GetDlgItem(preferences,id);
    bool list=id==90;
    LRESULT index=SendMessageW(w,list?LB_ADDSTRING:CB_ADDSTRING,0,(LPARAM)text);
    if(selected)SendMessageW(w,list?LB_SETCURSEL:CB_SETCURSEL,index,0);
}
int pref_read(int id,int kind,WCHAR *buf,int n){
    HWND w=GetDlgItem(preferences,id);
    if(!w)return -1;
    if(kind==FIELD)return GetWindowTextW(w,buf,n);
    return (int)SendMessageW(w,kind==CHECK?BM_GETCHECK:kind==LIST?LB_GETCURSEL:CB_GETCURSEL,0,0);
}
void pref_status(LPCWSTR text){SetDlgItemTextW(preferences,502,text);}
void pref_clear(int page){
    current_page=page;
    for(int id=10;id<=15;id++)InvalidateRect(GetDlgItem(preferences,id),NULL,TRUE);
    HWND next;
    for(HWND w=GetWindow(preferences,GW_CHILD);w;w=next){
        next=GetWindow(w,GW_HWNDNEXT);
        int id=GetDlgCtrlID(w);
        if(id>=20 && id<500)DestroyWindow(w);
    }
}
static INT_PTR CALLBACK pref_proc(HWND w,UINT msg,WPARAM wp,LPARAM lp){
    void *draft=(void*)GetWindowLongPtrW(w,DWLP_USER);
    int id=LOWORD(wp),code=HIWORD(wp);
    if(msg==WM_CTLCOLORDLG || msg==WM_CTLCOLORSTATIC){
        HDC dc=(HDC)wp;
        SetBkColor(dc,bg);SetTextColor(dc,ink);
        return (INT_PTR)pane_brush;
    }
    if(msg==WM_DRAWITEM){
        DRAWITEMSTRUCT *draw=(DRAWITEMSTRUCT*)lp;
        if(draw->CtlID<10 || draw->CtlID>15)return FALSE;
        HDC dc=draw->hDC;
        int saved=SaveDC(dc);
        RECT r=draw->rcItem;
        bool active=(int)draw->CtlID==current_page;
        FillRect(dc,&r,pane_brush);
        SelectObject(dc,GetStockObject(DC_BRUSH));SelectObject(dc,GetStockObject(DC_PEN));
        SetBkMode(dc,TRANSPARENT);
        COLORREF fill=active?selected:(draw->itemState&ODS_SELECTED)?over:bg;
        rounded(dc,r,fill,fill,10);
        if(active)rounded(dc,box(0,8,3,tall(r)-16),accent,accent,3);
        WCHAR text[48];GetWindowTextW(draw->hwndItem,text,48);
        r.left+=12;
        label(dc,r,active?title:body,active?highlight:ink,text,DT_LEFT);
        if(draw->itemState&ODS_FOCUS)DrawFocusRect(dc,&r);
        RestoreDC(dc,saved);
        return TRUE;
    }
    if(msg==WM_INITDIALOG){
        preferences=w;draft=(void*)lp;
        SetWindowLongPtrW(w,DWLP_USER,lp);
        SendDlgItemMessageW(w,501,WM_SETFONT,(WPARAM)title,TRUE);
        BOOL dark=GetRValue(bg)<128;
        DwmSetWindowAttribute(w,20,&dark,sizeof(dark));
        id=10;
    }else if(msg==WM_APP+2){
        if(!IsWindow((HWND)lp))return TRUE;
    }else if(msg==WM_COMMAND && !updating){
        if(id==IDCANCEL){EndDialog(w,IDCANCEL);return TRUE;}
        if(id==90 && code==LBN_DBLCLK)id=32;
        else if(id>=80 && id<=82 && code==CBN_SELENDOK){
            PostMessageW(w,WM_APP+2,id,lp);
            return TRUE;
        }
        else if(code!=BN_CLICKED || id>=80)return FALSE;
    }else return FALSE;
    if(updating)return TRUE;
    if((id==23 || id==35 || id==16) &&
        MessageBoxW(w,id==16?L"Discard unsaved changes and reload settings?":L"Remove this item from the draft?",
            L"Macro Deck",MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2)!=IDYES)return TRUE;
    updating=true;
    int arg=id>=80?(int)SendDlgItemMessageW(w,id,CB_GETCURSEL,0,0):
        (int)SendDlgItemMessageW(w,90,LB_GETCURSEL,0,0);
    bool done=settings_event(draft,id,arg);
    updating=false;
    if(done)EndDialog(w,IDOK);
    return TRUE;
}
bool settings_dialog(void *draft){
    modal=true;
    pane_brush=CreateSolidBrush(bg);
    heading_font=font(18,600,L"Segoe UI");
    INT_PTR result=DialogBoxParamW(GetModuleHandleW(NULL),MAKEINTRESOURCEW(2),window,pref_proc,(LPARAM)draft);
    DeleteObject(heading_font);DeleteObject(pane_brush);
    preferences=NULL;modal=false;
    return result==IDOK;
}
