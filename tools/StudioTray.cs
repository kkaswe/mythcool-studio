// MythCool Studio desktop front end for Windows. Runs in the standard user's launcher.
// No service, hotkeys or polling. The tray owns its window and only controls its Studio.
using System;
using System.IO;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Threading;

namespace MythCool {
public sealed class StudioTray : IDisposable {
    public const string Title = "MythCool Studio · 双屏控制台";
    public const string WindowClass = "MythCoolStudio.DesktopTray.1";
    public const uint IconId = 0x4d43;
    const uint Callback = 0x8000 + 93;
    const uint WM_CLOSE = 16, WM_DESTROY = 2, WM_TIMER = 0x113;
    const uint WM_CONTEXTMENU = 0x7b, WM_LBUTTONUP = 0x202, WM_RBUTTONUP = 0x205;
    const uint NIN_SELECT = 0x400, NIN_KEYSELECT = 0x401;
    const uint ADD = 0, DELETE = 2, SETVERSION = 4;
    const uint NIF_MESSAGE = 1, NIF_ICON = 2, NIF_TIP = 4, NIF_SHOWTIP = 0x80;
    const string Prefix = @"Local\MythCoolStudio1-desktop-";
    [StructLayout(LayoutKind.Sequential)] struct Pt { public int x,y; }
    [StructLayout(LayoutKind.Sequential)] struct Rect { public int l,t,r,b; }
    [StructLayout(LayoutKind.Sequential)] struct Msg { public IntPtr hwnd; public uint message; public UIntPtr w; public IntPtr l; public uint time; public Pt pt; public uint priv; }
    [StructLayout(LayoutKind.Sequential,CharSet=CharSet.Unicode)] struct WClass {
        public uint style; public WindowProc proc; public int clsExtra, wndExtra;
        public IntPtr mod, icon, cursor, background;
        public string menu, name;
    }
    [StructLayout(LayoutKind.Sequential,CharSet=CharSet.Unicode)] struct NotifyData {
        public int size; public IntPtr hwnd; public uint id, flags, message; public IntPtr icon;
        [MarshalAs(UnmanagedType.ByValTStr,SizeConst=128)] public string tip;
        public uint state,mask;
        [MarshalAs(UnmanagedType.ByValTStr,SizeConst=256)] public string info;
        public uint version;
        [MarshalAs(UnmanagedType.ByValTStr,SizeConst=64)] public string label;
        public uint extra; public Guid guid; public IntPtr balloon;
    }
    [StructLayout(LayoutKind.Sequential)] struct Identifier {public int size; public IntPtr window; public uint id; public Guid guid;}
    [StructLayout(LayoutKind.Sequential)] struct BarData {public int size; public IntPtr window; public uint message,edge; public Rect pos; public IntPtr param;}
    delegate IntPtr WindowProc(IntPtr win,uint msg,UIntPtr w,IntPtr l);
    const string UI = "user32.dll", Shell = "shell32.dll";
    [DllImport("kernel32.dll",CharSet=CharSet.Unicode)] static extern IntPtr GetModuleHandle(string name);
    [DllImport(UI,CharSet=CharSet.Unicode,SetLastError=true)] static extern ushort RegisterClass(ref WClass c);
    [DllImport(UI,CharSet=CharSet.Unicode)] static extern bool UnregisterClass(string n,IntPtr m);
    [DllImport(UI,CharSet=CharSet.Unicode,SetLastError=true)] static extern IntPtr CreateWindowEx(uint ex,string n,string t,uint s,int x,int y,int width,int height,IntPtr p,IntPtr menu,IntPtr m,IntPtr data);
    [DllImport(UI,CharSet=CharSet.Unicode)] static extern IntPtr DefWindowProc(IntPtr h,uint m,UIntPtr w,IntPtr l);
    [DllImport(UI,CharSet=CharSet.Unicode)] static extern int GetMessage(out Msg m,IntPtr win,uint first,uint last);
    [DllImport(UI,CharSet=CharSet.Unicode)] static extern IntPtr DispatchMessage(ref Msg m);
    [DllImport(UI,CharSet=CharSet.Unicode)] static extern bool PostMessage(IntPtr h,uint m,UIntPtr w,IntPtr l);
    [DllImport(UI,CharSet=CharSet.Unicode)] static extern uint RegisterWindowMessage(string name);
    [DllImport(UI)] static extern void PostQuitMessage(int code);
    [DllImport(UI)] static extern bool DestroyWindow(IntPtr win);
    [DllImport(UI)] static extern bool DestroyIcon(IntPtr icon);
    [DllImport(UI)] static extern IntPtr CreatePopupMenu();
    [DllImport(UI)] static extern bool DestroyMenu(IntPtr menu);
    [DllImport(UI,CharSet=CharSet.Unicode)] static extern bool AppendMenu(IntPtr menu,uint flags,UIntPtr id,string text);
    [DllImport(UI)] static extern bool SetForegroundWindow(IntPtr win);
    [DllImport(UI)] static extern bool GetCursorPos(out Pt p);
    [DllImport(UI)] static extern uint TrackPopupMenu(IntPtr menu,uint flags,int x,int y,int reserved,IntPtr win,IntPtr r);
    [DllImport(UI)] static extern UIntPtr SetTimer(IntPtr win,UIntPtr id,uint ms,IntPtr proc);
    [DllImport(UI)] static extern bool KillTimer(IntPtr win,UIntPtr id);
    [DllImport(UI,CharSet=CharSet.Unicode)] static extern IntPtr FindWindow(string cls,string title);
    [DllImport(UI)] static extern uint GetWindowThreadProcessId(IntPtr win,out int pid);
    [DllImport(Shell,CharSet=CharSet.Unicode)] static extern uint ExtractIconEx(string path,int index,IntPtr large,out IntPtr small,uint count);
    [DllImport(Shell,CharSet=CharSet.Unicode,SetLastError=true)] static extern bool Shell_NotifyIcon(uint op,ref NotifyData d);
    [DllImport(Shell)] static extern int Shell_NotifyIconGetRect(ref Identifier id,out Rect r);
    [DllImport(Shell)] static extern UIntPtr SHAppBarMessage(uint op,ref BarData data);
    static readonly IntPtr Z = IntPtr.Zero;
    static readonly UIntPtr TimerId = new UIntPtr(1);
    readonly Process player;
    readonly string exe;
    readonly int pid;
    readonly bool diagnostic;
    readonly Thread thread;
    readonly ManualResetEvent ready = new ManualResetEvent(false);
    readonly WindowProc proc;
    IntPtr window, icon;
    uint taskbarCreated;
    volatile bool stopping, registered;
    bool v4;
    int retries, disposed;
    public string Error {get;private set;}
    public bool Registered { get {return registered;} }
    public long Window {get {return window.ToInt64();}}
    public int Player {get {return pid;}}
    public static StudioTray Start(Process player,string path,bool diagnostic) {
        string full = Path.GetFullPath(path);
        using(var self=Process.GetCurrentProcess()) {
            if (player == null || player.HasExited || !String.Equals(Path.GetFileName(full),"MythCool-Rust.exe",StringComparison.OrdinalIgnoreCase)
                || !String.Equals(player.MainModule.FileName,full,StringComparison.OrdinalIgnoreCase)
                || player.SessionId != self.SessionId)
                throw new ArgumentException("Studio is not running from this installation and session.");
        }
        var t = new StudioTray(player,full,diagnostic);
        t.thread.Start();
        if (!t.ready.WaitOne(9000) || !t.registered) {
            t.Dispose();
            throw new InvalidOperationException(t.Error ?? "Tray startup timed out.");
        }
        return t;
    }
    StudioTray(Process p,string path,bool checkOnly) {
        player=p; exe=path; pid=p.Id; proc=OnMessage; diagnostic=checkOnly;
        thread=new Thread(Run);
        thread.IsBackground=true; thread.Name="MythCool tray";
        thread.SetApartmentState(ApartmentState.STA);
    }
    static string Caption(int id) {return "MythCool Studio Desktop Tray " + id;}
    // Public diagnostic accepts only this UI's class, exact caption, and verified process.
    public static int[] Inspect(int playerId,int hostId) {
        IntPtr h=FindWindow(WindowClass,Caption(playerId));
        int owner;
        if (h==Z || GetWindowThreadProcessId(h,out owner)==0 || owner!=hostId) return new int[0];
        Identifier id=new Identifier {size=Marshal.SizeOf(typeof(Identifier)),window=h,id=IconId};
        Rect r;
        int hr=Shell_NotifyIconGetRect(ref id,out r);
        BarData b=new BarData {size=Marshal.SizeOf(typeof(BarData))};
        bool bar=SHAppBarMessage(5,ref b)!=UIntPtr.Zero;
        return new int[]{hr,r.l,r.t,r.r,r.b,bar?1:0,b.pos.l,b.pos.t,b.pos.r,b.pos.b};
    }
    // When Tauri already has a working icon, keep the native owner. Never add a duplicate.
    public static bool HasNativeIcon(int playerId) {
        IntPtr h=IntPtr.Zero;
        for(int i=0;i<512;i++){
            h=FindWindowEx(Z,h,"tray_icon_app",null);
            if(h==Z)break;
            int owner;
            if(GetWindowThreadProcessId(h,out owner)==0 || owner!=playerId)continue;
            for(uint n=1;n<=3;n++){
                Identifier d=new Identifier {size=Marshal.SizeOf(typeof(Identifier)),window=h,id=n};
                Rect r;
                if(Shell_NotifyIconGetRect(ref d,out r)>=0)return true;
            }
        }
        return false;
    }
    [DllImport(UI,CharSet=CharSet.Unicode)] static extern IntPtr FindWindowEx(IntPtr p,IntPtr after,string cls,string caption);
    NotifyData Data() {
        return new NotifyData {size=Marshal.SizeOf(typeof(NotifyData)),hwnd=window,id=IconId,icon=icon,
            flags=NIF_MESSAGE|NIF_ICON|NIF_TIP|NIF_SHOWTIP,message=Callback,tip=Title,version=4};
    }
    bool Register(){
        NotifyData data=Data();
        if (!Shell_NotifyIcon(ADD,ref data)){
            Error="Shell_NotifyIcon failed ("+Marshal.GetLastWin32Error()+")";return false;
        }
        v4=Shell_NotifyIcon(SETVERSION,ref data);
        Error=null;registered=true;retries=0;
        return true;
    }
    void Remove(){
        if(registered){var d=Data();Shell_NotifyIcon(DELETE,ref d);registered=false;}
    }
    void Run() {
        IntPtr mod=GetModuleHandle(null);
        ushort atom=0;
        bool taken=false;
        using (Mutex one=new Mutex(false,@"Local\MythCoolStudio1-desktop-"+pid)) {
            try {
                try {taken=one.WaitOne(0);} catch(AbandonedMutexException){taken=true;}
                if (!taken || HasNativeIcon(pid)){ Error="Studio already has a notification icon.";return; }
                if(ExtractIconEx(exe,0,Z,out icon,1)!=1 || icon==Z){Error="No Studio icon in the executable.";return;}
                taskbarCreated=RegisterWindowMessage("TaskbarCreated");
                WClass cls=new WClass {proc=proc,mod=mod,name=WindowClass};
                atom=RegisterClass(ref cls);
                if(atom==0){Error="RegisterClass "+Marshal.GetLastWin32Error();return;}
                window=CreateWindowEx(0,WindowClass,Caption(pid),0x80000000,0,0,0,0,Z,Z,mod,Z);
                if(window==Z){Error="CreateWindow "+Marshal.GetLastWin32Error();return;}
                if(player.HasExited || stopping || !Register())return;
                ready.Set();
                Msg msg;
                while(!stopping && GetMessage(out msg,Z,0,0)>0)DispatchMessage(ref msg);
            }catch(Exception e){Error=e.Message;}
            finally{
                Remove();
                if(window!=Z){DestroyWindow(window);window=Z;}
                if(atom!=0)UnregisterClass(WindowClass,mod);
                if(icon!=Z){DestroyIcon(icon);icon=Z;}
                if(taken)one.ReleaseMutex();
                ready.Set();
                GC.KeepAlive(proc);
            }
        }
    }
    bool Signal(string name) {
        if(player.HasExited)return false;
        using(EventWaitHandle ev=EventWaitHandle.OpenExisting(name))return ev.Set();
    }
    public bool Open(){return Signal(Prefix+"open-"+pid);}
    public bool RequestExit(){return Signal(Prefix+"quit-"+pid);}
    void Power(bool on){
        if(diagnostic || player.HasExited)return;
        var cfg=new ProcessStartInfo(exe,on?"on --screen all --json":"off --screen all --json");
        cfg.UseShellExecute=false;cfg.CreateNoWindow=true;cfg.WorkingDirectory=Path.GetDirectoryName(exe);
        using(var p=Process.Start(cfg)){
            if(p==null || !p.WaitForExit(15000) || p.ExitCode!=0)Open();
        }
    }
    void Menu(IntPtr win,UIntPtr input){
        Pt p;
        if(v4){
            uint xy=unchecked((uint)input.ToUInt64());
            p=new Pt {x=unchecked((short)xy),y=unchecked((short)(xy>>16))};
            if(p.x==-1 && p.y==-1 && !GetCursorPos(out p))return;
        }else if(!GetCursorPos(out p))return;
        IntPtr menu=CreatePopupMenu();if(menu==Z)return;
        uint action=0;
        try{
            AppendMenu(menu,0,(UIntPtr)1,"打开双屏控制台");
            AppendMenu(menu,0x800,UIntPtr.Zero,null);
            AppendMenu(menu,0,(UIntPtr)2,"开启在线屏幕");
            AppendMenu(menu,0,(UIntPtr)3,"关闭在线屏幕");
            AppendMenu(menu,0x800,UIntPtr.Zero,null);
            AppendMenu(menu,0,(UIntPtr)4,"退出控制台");
            SetForegroundWindow(win);
            action=TrackPopupMenu(menu,0x100|0x20|0x02,p.x,p.y,0,win,Z);
            PostMessage(win,0,UIntPtr.Zero,Z);
        }finally{DestroyMenu(menu);}
        if (action==1) Open();
        if (action==4) RequestExit();
        if (action==2 || action==3) ThreadPool.QueueUserWorkItem(delegate {
            try {Power(action==2);} catch(Exception e){Error=e.Message;}
        });
    }
    IntPtr OnMessage(IntPtr win,uint msg,UIntPtr w,IntPtr l){
        try {
            if(msg==Callback && registered && !stopping && !diagnostic){
                if(v4 && ((unchecked((uint)l.ToInt64())>>16)&0xffff)!=IconId) return Z;
                if(!v4 && w.ToUInt64()!=IconId) return Z;
                uint ev=unchecked((uint)l.ToInt64()) & 0xffff;
                if(v4 ? (ev==NIN_SELECT || ev==NIN_KEYSELECT) : ev==WM_LBUTTONUP)Open();
                if(v4 ? ev==WM_CONTEXTMENU : ev==WM_RBUTTONUP)Menu(win,w);
                return Z;
            }
            if(taskbarCreated!=0 && msg==taskbarCreated && !stopping){
                registered=false; retries=0;
                if(!Register())SetTimer(win,TimerId,1500,Z);
                return Z;
            }
            if(msg==WM_TIMER && w==TimerId){
                if(stopping || registered || Register() || ++retries>=20)KillTimer(win,TimerId);
                return Z;
            }
            if(msg==WM_CLOSE){if(stopping)PostQuitMessage(0);return Z;}
            if(msg==WM_DESTROY){PostQuitMessage(0);return Z;}
            return DefWindowProc(win,msg,w,l);
        }catch(Exception e){Error=e.Message;return Z;}
    }
    public void Dispose(){
        if(Interlocked.Exchange(ref disposed,1)!=0)return;
        stopping=true;
        IntPtr h=window;
        if(h!=Z)PostMessage(h,WM_CLOSE,UIntPtr.Zero,Z);
        if(thread.Join(3500))ready.Dispose();
    }
}
}
