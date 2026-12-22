#include <powrprof.h>
#include <wtsapi32.h>

static bool held(WORD k) { return GetAsyncKeyState(k) & 0x8000; }
static INPUT key_event(WORD k, bool up) {
    DWORD flags = up ? KEYEVENTF_KEYUP : 0;
    if ((k >= VK_PRIOR && k <= VK_DELETE) || k == VK_LWIN ||
        (k >= VK_VOLUME_MUTE && k <= VK_MEDIA_PLAY_PAUSE))
        flags |= KEYEVENTF_EXTENDEDKEY;
    return (INPUT){.type=INPUT_KEYBOARD, .ki={.wVk=k,.dwFlags=flags}};
}

bool chord(const WORD *keys, int n) {
    const WORD mods[] = {VK_CONTROL,VK_MENU,VK_SHIFT,VK_LWIN,VK_RWIN};
    INPUT events[256];
    int count=0;
    for (unsigned i=0;i<ARRAYSIZE(mods);i++) {
        if (!held(mods[i])) continue;
        int j=0;
        while (j<n && keys[j]!=mods[i]) j++;
        if (j==n) return false;
    }
    for (int i=0;i<n;i++) {
        if (held(keys[i])) continue;
        if (count>=128) return false;
        events[count++]=key_event(keys[i],false);
    }
    if (!count) return false;
    for (int i=0;i<count;i++) events[count+i]=key_event(events[count-1-i].ki.wVk,true);
    int sent=SendInput(2*count,events,sizeof(INPUT));
    if (sent && sent<2*count) {
        int held_count=min(sent,2*count-sent);
        SendInput(held_count,events+2*count-held_count,sizeof(INPUT));
    }
    return sent==2*count;
}

bool mouse(int kind, int x, int y) {
    INPUT ev[4]={0};
    int n=0;
    if (kind>=4) {
        DWORD down=kind==6?MOUSEEVENTF_RIGHTDOWN:kind==7?MOUSEEVENTF_MIDDLEDOWN:MOUSEEVENTF_LEFTDOWN;
        for (int i=0;i<(kind==5?2:1);i++) {
            ev[n++]=(INPUT){.type=INPUT_MOUSE,.mi={.dwFlags=down}};
            ev[n++]=(INPUT){.type=INPUT_MOUSE,.mi={.dwFlags=down<<1}};
        }
    } else {
        bool ctrl=kind==3 && !held(VK_CONTROL);
        if (ctrl) ev[n++]=key_event(VK_CONTROL,false);
        if (!kind) ev[n++]=(INPUT){.type=INPUT_MOUSE,.mi={.dx=x,.dy=y,.dwFlags=MOUSEEVENTF_MOVE}};
        else ev[n++]=(INPUT){.type=INPUT_MOUSE,.mi={.mouseData=x*WHEEL_DELTA,.dwFlags=kind==2?MOUSEEVENTF_HWHEEL:MOUSEEVENTF_WHEEL}};
        if (ctrl) ev[n++]=key_event(VK_CONTROL,true);
    }
    int sent=SendInput(n,ev,sizeof(INPUT));
    if (sent && sent<n && (kind==3 || (sent&1))) SendInput(1,&ev[n-1],sizeof(INPUT));
    return sent==n;
}

static bool power_action(UINT flags) {
    HANDLE token;
    if (!OpenProcessToken(GetCurrentProcess(),TOKEN_ADJUST_PRIVILEGES|TOKEN_QUERY,&token)) return false;
    TOKEN_PRIVILEGES p={.PrivilegeCount=1},old;
    DWORD size=sizeof(old);
    p.Privileges[0].Attributes=SE_PRIVILEGE_ENABLED;
    bool enabled=LookupPrivilegeValueW(NULL,SE_SHUTDOWN_NAME,&p.Privileges[0].Luid)
        && AdjustTokenPrivileges(token,FALSE,&p,sizeof(old),&old,&size) && GetLastError()==ERROR_SUCCESS;
    bool ok=enabled && (flags?ExitWindowsEx(flags,0):SetSuspendState(FALSE,FALSE,FALSE));
    if (enabled) AdjustTokenPrivileges(token,FALSE,&old,0,NULL,NULL);
    CloseHandle(token);
    return ok;
}

bool desktop(LPCWSTR cmd) {
    HWND w=GetForegroundWindow();
    if (!w) return false;
    if (!wcscmp(cmd,L"minimize")) return ShowWindowAsync(w,SW_MINIMIZE);
    if (!wcscmp(cmd,L"maximize")) return ShowWindowAsync(w,SW_MAXIMIZE);
    if (!wcscmp(cmd,L"restore")) return ShowWindowAsync(w,SW_RESTORE);
    if (!wcscmp(cmd,L"above")) return SetWindowPos(w,(GetWindowLongPtrW(w,GWL_EXSTYLE)&WS_EX_TOPMOST)?HWND_NOTOPMOST:HWND_TOPMOST,0,0,0,0,SWP_NOMOVE|SWP_NOSIZE|SWP_NOACTIVATE);
    if (!wcscmp(cmd,L"lock_screen")) return LockWorkStation();
    if (!wcscmp(cmd,L"switch_user")) return WTSDisconnectSession(WTS_CURRENT_SERVER_HANDLE,WTS_CURRENT_SESSION,FALSE);
    if (!wcscmp(cmd,L"logout")) return ExitWindowsEx(EWX_LOGOFF,0);
    if (!wcscmp(cmd,L"suspend")) return power_action(0);
    if (!wcscmp(cmd,L"restart")) return power_action(EWX_REBOOT);
    if (!wcscmp(cmd,L"power_off")) return power_action(EWX_POWEROFF);
    if (!wcscmp(cmd,L"magnifying_lens")) {
        WORD keys[]={VK_LWIN,FindWindowW(L"MagUIClass",NULL)?VK_ESCAPE:VK_OEM_PLUS};
        return chord(keys,2);
    }
    if (!wcscmp(cmd,L"reduced_motion")) {
        BOOL on;
        return SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION,0,&on,0) &&
            SystemParametersInfoW(SPI_SETCLIENTAREAANIMATION,0,(PVOID)(INT_PTR)!on,SPIF_UPDATEINIFILE|SPIF_SENDCHANGE);
    }
    return false;
}
