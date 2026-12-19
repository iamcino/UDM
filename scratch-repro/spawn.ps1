Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices;
public static class Spawn {
  [StructLayout(LayoutKind.Sequential)] struct SI { public int cb; IntPtr a,b,c; int d,e,f,g,h,i,j,k; short l,m; IntPtr n,o,p,q; }
  [StructLayout(LayoutKind.Sequential)] struct SIX { public SI si; public IntPtr attr; }
  [StructLayout(LayoutKind.Sequential)] struct PI { public IntPtr hp, ht; public int pid, tid; }
  [DllImport("kernel32", SetLastError=true)] static extern bool InitializeProcThreadAttributeList(IntPtr l, int c, int f, ref IntPtr s);
  [DllImport("kernel32", SetLastError=true)] static extern bool UpdateProcThreadAttribute(IntPtr l, uint f, IntPtr a, IntPtr v, IntPtr s, IntPtr p, IntPtr r);
  [DllImport("kernel32", SetLastError=true)] static extern IntPtr OpenProcess(uint a, bool i, int pid);
  [DllImport("kernel32", SetLastError=true, CharSet=CharSet.Unicode)] static extern bool CreateProcessW(string app, string cmd, IntPtr pa, IntPtr ta, bool inh, uint flags, IntPtr env, string cwd, ref SIX si, out PI pi);
  public static int Run(int parent, string cmd) {
    IntPtr size = IntPtr.Zero; InitializeProcThreadAttributeList(IntPtr.Zero, 1, 0, ref size);
    IntPtr list = Marshal.AllocHGlobal(size); InitializeProcThreadAttributeList(list, 1, 0, ref size);
    IntPtr h = OpenProcess(0x0080 | 0x0400, false, parent);
    if (h == IntPtr.Zero) throw new Exception("OpenProcess " + Marshal.GetLastWin32Error());
    IntPtr hv = Marshal.AllocHGlobal(IntPtr.Size); Marshal.WriteIntPtr(hv, h);
    if (!UpdateProcThreadAttribute(list, 0, (IntPtr)0x00020000, hv, (IntPtr)IntPtr.Size, IntPtr.Zero, IntPtr.Zero)) throw new Exception("Update " + Marshal.GetLastWin32Error());
    SIX si = new SIX(); si.si.cb = Marshal.SizeOf(typeof(SIX)); si.attr = list; PI pi;
    if (!CreateProcessW(null, cmd, IntPtr.Zero, IntPtr.Zero, false, 0x00080000, IntPtr.Zero, null, ref si, out pi)) throw new Exception("Create " + Marshal.GetLastWin32Error());
    return pi.pid;
  }
}
'@
