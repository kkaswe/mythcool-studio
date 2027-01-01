// MIT. On-demand sensor worker. No shell, network, remote commands, or output paths.
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.IO.MemoryMappedFiles;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Security.AccessControl;
using System.Security.Principal;
using System.Text;
using System.Threading;
using LibreHardwareMonitor.Hardware;
using LibreHardwareMonitor.KernelDriver;
[assembly: AssemblyTitle("Myth.Cool Studio | CPU temperature")]
[assembly: AssemblyProduct("Myth.Cool Studio")]
[assembly: AssemblyVersion("1.2.0.0")]
[assembly: AssemblyFileVersion("1.2.0.0")]

internal static class CpuTemperature
{
    const string MapName=@"Local\MythCool.Cpu.Sensors.v1";
    const uint Magic=0x3154434D; // MCT1
    const int Capacity=512;
    static uint sequence;
    static bool probing;
    static Process parent;
    static EventWaitHandle stop;
    static MemoryMappedViewAccessor writer;
    static int owner;
    static int pid;
    static readonly Encoding Utf8=new UTF8Encoding(false);
    static readonly Dictionary<string,Assembly> Libraries=new Dictionary<string,Assembly>(StringComparer.OrdinalIgnoreCase);
    static void LoadLibraries()
    {
        AppDomain.CurrentDomain.AssemblyResolve+=delegate(object sender, ResolveEventArgs ev) {
            Assembly value;
            return Libraries.TryGetValue(new AssemblyName(ev.Name).Name,out value) ? value : null;
        };
        var self=Assembly.GetExecutingAssembly();
        foreach (string name in self.GetManifestResourceNames()) {
            if (!name.EndsWith(".dll",StringComparison.Ordinal)) continue;
            using(var stream=self.GetManifestResourceStream(name))
            using(var bytes=new MemoryStream()) {
                stream.CopyTo(bytes);
                var lib=Assembly.Load(bytes.ToArray());
                Libraries.Add(lib.GetName().Name,lib);
            }
        }
    }
    [MethodImpl(MethodImplOptions.NoInlining)]
    static int Check()
    {
        Console.WriteLine("{0}, {1}, {2}", typeof(Computer).Assembly.FullName, HardwareDriverKind.Hawk, Libraries.Count);
        return Libraries.Count==16 ? 0 : 10;
    }
    static long Now() { return DateTimeOffset.UtcNow.ToUnixTimeMilliseconds(); }
    static void Publish(int milli, int kind, string message)
    {
        byte[] msg=Utf8.GetBytes(message ?? "");
        int size=Math.Min(Capacity-40, msg.Length);
        writer.Write(4,++sequence);
        Thread.MemoryBarrier();
        writer.Write(0,Magic);
        writer.Write(8,Now());
        writer.Write(16,milli);
        writer.Write(20,kind);
        writer.Write(24,pid);
        writer.Write(28,owner);
        writer.Write(32,size);
        writer.WriteArray(40,msg,0,size);
        Thread.MemoryBarrier();
        writer.Write(4,++sequence);
    }
    static bool Finished(int delay)
    {
        if (probing) { Thread.Sleep(delay); return false; }
        return parent.HasExited || stop.WaitOne(delay) || parent.HasExited;
    }
    static bool Bind(string[] args)
    {
        if (args.Length==1 && args[0]=="--probe") { probing=true; return true; }
        if(args.Length!=2 || args[0]!="--watch" ||
           !Int32.TryParse(args[1],NumberStyles.None,CultureInfo.InvariantCulture,out owner) || owner<=0) return false;
        parent=Process.GetProcessById(owner);
        string here=Path.GetDirectoryName(Assembly.GetExecutingAssembly().Location);
        string expected=Path.GetFullPath(Path.Combine(here,"..","MythCool-Rust.exe"));
        if (parent.SessionId!=Process.GetCurrentProcess().SessionId ||
            !String.Equals(parent.MainModule.FileName,expected,StringComparison.OrdinalIgnoreCase)) return false;
        stop=EventWaitHandle.OpenExisting(@"Local\MythCool.Cpu.Stop."+owner,EventWaitHandleRights.Synchronize);
        return !Finished(0);
    }
    static int Main(string[] args)
    {
        try
        {
            pid=Process.GetCurrentProcess().Id;
            if(args.Length==1 && args[0]=="--check") { LoadLibraries(); return Check(); }
            if(!Bind(args)) return 2;
            var identity=WindowsIdentity.GetCurrent();
            if(!new WindowsPrincipal(identity).IsInRole(WindowsBuiltInRole.Administrator)) return 5;
            var rights=new MemoryMappedFileSecurity();
            rights.AddAccessRule(new AccessRule<MemoryMappedFileRights>(identity.User,MemoryMappedFileRights.FullControl,AccessControlType.Allow));
            using(var map=MemoryMappedFile.CreateNew(MapName,Capacity,MemoryMappedFileAccess.ReadWrite,
                    MemoryMappedFileOptions.None,rights,HandleInheritability.None))
            using(writer=map.CreateViewAccessor(0,Capacity,MemoryMappedFileAccess.Write))
            {
                try
                {
                    Publish(0,0,"Opening CPU");
                    LoadLibraries();
                    Thread.CurrentThread.CurrentCulture=CultureInfo.InvariantCulture;
                    Thread.CurrentThread.CurrentUICulture=CultureInfo.GetCultureInfo("en-US");
                    return Sample();
                }
                catch(Exception ex)
                {
                    var e=ex.GetBaseException();
                    Publish(0,-1,e.GetType().Name+" "+e.Message+" "+(probing?e.StackTrace:""));
                    Finished(5500);
                    return 6;
                }
            }
        }
        catch(IOException){return 7;}
        catch(Exception){return 8;}
        finally {
            if (stop!=null) stop.Dispose();
            if (parent!=null) parent.Dispose();
        }
    }
    // Delayed JIT keeps the embedded dependencies available before the first library call.
    [MethodImpl(MethodImplOptions.NoInlining)]
    static int Sample()
    {
        HardwareDriver.Kind=HardwareDriverKind.Hawk;
        var computer=new Computer { IsCpuEnabled=true };
        int valid=0, misses=0;
        try
        {
            computer.Open();
            for(int tick=0; !probing || tick<10; tick++)
            {
                double temp=0;
                int rank=100;
                string label="";
                var diagnostic=new StringBuilder();
                foreach(var hw in computer.Hardware)
                {
                    if(hw.HardwareType!=HardwareType.Cpu) continue;
                    hw.Update();
                    if(probing) diagnostic.Append(hw.Name).Append(": ");
                    foreach(var sensor in hw.Sensors)
                    {
                        if(sensor.SensorType!=SensorType.Temperature) continue;
                        string name=sensor.Name;
                        float? value=sensor.Value;
                        if(probing) diagnostic.Append(name).Append('=').Append(value).Append(' ');
                        if(!value.HasValue || !(value.Value>0 && value.Value<=125)) continue;
                        string key=name.ToLowerInvariant();
                        int priority=key.Contains("tctl/tdie") ? 1 :
                            key.Contains("cpu package") ? 2 :
                            key.Contains("tdie") ? 3 :
                            key.Contains("tctl") ? 4 :
                            key.Contains("core average") ? 5 :
                            key.Contains("core max") ? 6 : 100;
                        if(priority<rank) { rank=priority; temp=value.Value; label=name; }
                    }
                }
                if(rank==100) {
                    Publish(0,-2,probing ? "No CPU package sensor. "+diagnostic : "No CPU package sensor");
                    if(++misses>=15) return 9;
                } else {
                    Publish((int)Math.Round(temp*1000),rank,probing ? diagnostic.ToString() : label);
                    valid++; misses=0;
                }
                if(Finished(1000)) break;
            }
            return valid>0?0:9;
        }
        finally
        {
            try { computer.Close(); } finally { HardwareDriver.Close(); }
        }
    }
}
