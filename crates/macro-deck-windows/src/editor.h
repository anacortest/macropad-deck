#include <commdlg.h>
#include <shlobj.h>
static bool modal;
struct Form { WCHAR name[256],icon[256],action[16384];int mode; LPCWSTR review; };
static INT_PTR CALLBACK edit_proc(HWND w,UINT msg,WPARAM wp,LPARAM lp){
    struct Form *f=(struct Form*)GetWindowLongPtrW(w,DWLP_USER);
    if(msg==WM_INITDIALOG){
        f=(struct Form*)lp;
        SetWindowLongPtrW(w,DWLP_USER,lp);
        SetWindowTextW(w,f->mode==1?L"New application profile":(f->mode==2 || f->mode==3)?L"Review profile":L"Edit button");
        SetDlgItemTextW(w,101,f->mode?L"Profile name":L"Button label");
        SetDlgItemTextW(w,102,f->mode==1?L"Executable (for example notepad.exe)":(f->mode==2 || f->mode==3)?L"Author":L"Fluent icon code (for example U+E8C8) or leave blank for automatic");
        SetDlgItemTextW(w,103,f->mode==1?L"Description":(f->mode==2 || f->mode==3)?L"Review the rules and actions. Install only profiles you trust.":L"Shortcut (for example Ctrl+Shift+S) or action JSON");
        if((f->mode==2 || f->mode==3))SetDlgItemTextW(w,IDOK,L"Install");
        if(f->mode==4 || f->mode==5){
            SetWindowTextW(w,f->mode==4?L"Edit profile":L"New submenu");
            SetDlgItemTextW(w,101,f->mode==4?L"Profile name":L"Submenu name");
            SetDlgItemTextW(w,102,f->mode==4?L"Executable regular expression (blank for manual selection)":L"Fluent icon code (optional)");
            SetDlgItemTextW(w,103,f->mode==4?L"Description":L"Display mode (inline or page)");
        }
        if(f->mode==3){
            SetWindowTextW(w,L"Confirm application launch");
            SetDlgItemTextW(w,101,L"Executable");
            SetDlgItemTextW(w,102,L"Action");
            SetDlgItemTextW(w,103,L"Review the full command before running it.");
            SetDlgItemTextW(w,IDOK,L"Run");
        }
        for(int i=0;i<3;i++){
            SendDlgItemMessageW(w,201+i,EM_SETLIMITTEXT,i==2?((f->mode==2 || f->mode==3)?0x7ffffffe:16383):255,0);
            SetDlgItemTextW(w,201+i,i==0?f->name:i==1?f->icon:(f->mode==2 || f->mode==3)?f->review:f->action);
            if((f->mode==2 || f->mode==3))SendDlgItemMessageW(w,201+i,EM_SETREADONLY,TRUE,0);
        }
        if((f->mode==2 || f->mode==3) && GetWindowTextLengthW(GetDlgItem(w,203))<lstrlenW(f->review)){
            EnableWindow(GetDlgItem(w,IDOK),FALSE);
            SetDlgItemTextW(w,103,L"Review truncated. Installation unavailable.");
        }
        return TRUE;
    }
    if(msg==WM_COMMAND && (LOWORD(wp)==IDOK || LOWORD(wp)==IDCANCEL)){
        if(LOWORD(wp)==IDOK && f->mode!=2){
            GetDlgItemTextW(w,201,f->name,256);
            GetDlgItemTextW(w,202,f->icon,256);
            GetDlgItemTextW(w,203,f->action,16384);
        }
        EndDialog(w,LOWORD(wp));return TRUE;
    }
    return FALSE;
}
bool edit_form(struct Form *f){
    bool was_modal=modal;modal=true;
    INT_PTR result=DialogBoxParamW(GetModuleHandleW(NULL),MAKEINTRESOURCEW(1),preferences?preferences:window,edit_proc,(LPARAM)f);
    modal=was_modal;
    return result==IDOK;
}
bool bundle_path(WCHAR *path,DWORD capacity,bool save){
    static const WCHAR profiles[]=L"Macro Deck profiles (*.macrodeck)\0*.macrodeck\0";
    static const WCHAR import_types[]=L"All files (*.*)\0*.*\0Macro Deck profiles (*.macrodeck)\0*.macrodeck\0";
    OPENFILENAMEW dialog={.lStructSize=sizeof(dialog),.hwndOwner=preferences?preferences:window,
        .lpstrTitle=save?L"Export Macro Deck profile":L"Import a .macrodeck profile",
        .lpstrFilter=save?profiles:import_types,.nFilterIndex=1,.lpstrFile=path,.nMaxFile=capacity,
        .Flags=OFN_EXPLORER|OFN_NOCHANGEDIR|OFN_PATHMUSTEXIST|(save?0:(OFN_FILEMUSTEXIST|OFN_FORCESHOWHIDDEN))};
    bool was_modal=modal;modal=true;
    bool ok=save?GetSaveFileNameW(&dialog):GetOpenFileNameW(&dialog);
    DWORD error=ok?0:CommDlgExtendedError();
    if(error){
        WCHAR message[128];
        swprintf(message,128,L"Could not open the file dialog (0x%lX).",error);
        MessageBoxW(dialog.hwndOwner,message,L"Macro Deck",MB_ICONERROR);
    }
    modal=was_modal;
    return ok;
}

bool reveal_export(LPCWSTR path,LPCWSTR message){
    SHChangeNotify(SHCNE_CREATE,SHCNF_PATHW|SHCNF_FLUSHNOWAIT,path,NULL);
    bool was_modal=modal;modal=true;
    int result=MessageBoxW(preferences?preferences:window,message,L"Profile exported",
        MB_YESNO|MB_ICONINFORMATION);
    modal=was_modal;
    return result==IDYES;
}

struct ButtonForm {
    struct Form base;
    LPCWSTR choices;
    int index,guard,home;
};
static void update_action(HWND w){
    bool custom=SendDlgItemMessageW(w,204,CB_GETCURSEL,0,0)==0;
    EnableWindow(GetDlgItem(w,203),custom);
    EnableWindow(GetDlgItem(w,105),custom);
}
static INT_PTR CALLBACK button_proc(HWND w,UINT msg,WPARAM wp,LPARAM lp){
    static const WCHAR *icons[]={L"Automatic",L"Files",L"Clipboard",L"Search",L"Settings",L"Keyboard",L"Window",L"Play",L"Home",L"Star",L"Edit",L"Camera"};
    static const WORD codes[]={0,0xe8b7,0xe77f,0xe721,0xe713,0xe765,0xe740,0xe768,0xe80f,0xe734,0xe70f,0xe722};
    struct ButtonForm *b=(struct ButtonForm*)GetWindowLongPtrW(w,DWLP_USER);
    if(msg==WM_INITDIALOG){
        b=(struct ButtonForm*)lp;
        SetWindowLongPtrW(w,DWLP_USER,lp);
        SendDlgItemMessageW(w,201,EM_SETLIMITTEXT,255,0);
        SendDlgItemMessageW(w,202,CB_LIMITTEXT,255,0);
        SendDlgItemMessageW(w,203,EM_SETLIMITTEXT,16383,0);
        SetDlgItemTextW(w,201,b->base.name);
        SetDlgItemTextW(w,203,b->base.action);
        for(unsigned n=0;n<ARRAYSIZE(icons);n++)SendDlgItemMessageW(w,202,CB_ADDSTRING,0,(LPARAM)icons[n]);
        if(b->base.icon[0])SetDlgItemTextW(w,202,b->base.icon);
        else SendDlgItemMessageW(w,202,CB_SETCURSEL,0,0);
        for(LPCWSTR p=b->choices;*p;p+=lstrlenW(p)+1)
            SendDlgItemMessageW(w,204,CB_ADDSTRING,0,(LPARAM)p);
        SendDlgItemMessageW(w,204,CB_SETCURSEL,b->index,0);
        CheckDlgButton(w,205,b->guard);
        SendDlgItemMessageW(w,206,CB_ADDSTRING,0,(LPARAM)L"Submenu default");
        SendDlgItemMessageW(w,206,CB_ADDSTRING,0,(LPARAM)L"Return home");
        SendDlgItemMessageW(w,206,CB_ADDSTRING,0,(LPARAM)L"Stay here");
        SendDlgItemMessageW(w,206,CB_SETCURSEL,b->home,0);
        update_action(w);
        return TRUE;
    }
    if(msg!=WM_COMMAND)return FALSE;
    if(LOWORD(wp)==204 && HIWORD(wp)==CBN_SELCHANGE){update_action(w);return TRUE;}
    if(LOWORD(wp)==IDCANCEL){EndDialog(w,IDCANCEL);return TRUE;}
    if(LOWORD(wp)!=IDOK)return FALSE;
    GetDlgItemTextW(w,201,b->base.name,256);
    GetDlgItemTextW(w,202,b->base.icon,256);
    for(unsigned n=0;n<ARRAYSIZE(icons);n++){
        if(!wcscmp(b->base.icon,icons[n])){
            if(n)wsprintfW(b->base.icon,L"U+%04X",codes[n]);
            else b->base.icon[0]=0;
            break;
        }
    }
    GetDlgItemTextW(w,203,b->base.action,16384);
    b->index=SendDlgItemMessageW(w,204,CB_GETCURSEL,0,0);
    b->guard=IsDlgButtonChecked(w,205);
    b->home=SendDlgItemMessageW(w,206,CB_GETCURSEL,0,0);
    if(!b->base.name[0] || (!b->index && !b->base.action[0])){
        MessageBoxW(w,L"Enter a label and select an action.",L"Macro Deck",MB_ICONINFORMATION);return TRUE;
    }
    EndDialog(w,IDOK);return TRUE;
}
bool button_dialog(struct ButtonForm *button){
    return DialogBoxParamW(GetModuleHandleW(NULL),MAKEINTRESOURCEW(3),preferences,button_proc,(LPARAM)button)==IDOK;
}
