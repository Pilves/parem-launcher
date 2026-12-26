import android.content.ComponentName;
import android.os.IBinder;
import java.lang.reflect.*;

/** Runs as root: puts a live wallpaper on Home without Android's picker. */
public class LiveSet {
    public static void main(String[] a) throws Exception {
        ComponentName name = ComponentName.unflattenFromString(a[0]);
        IBinder b = (IBinder) Class.forName("android.os.ServiceManager").getMethod("getService", String.class).invoke(null, "wallpaper");
        Object wm = Class.forName("android.app.IWallpaperManager$Stub").getMethod("asInterface", IBinder.class).invoke(null, b);
        for (int pass = 0; pass < 2; pass++) for (Method m : wm.getClass().getMethods()) {
            if (!m.getName().startsWith("setWallpaperComponent")) continue;
            Class<?>[] p = m.getParameterTypes();
            if (p.length == 0 || p[0] != ComponentName.class || (pass == 0) != (p.length == 1)) continue;
            Object[] v = new Object[p.length]; v[0] = name; int ints = 0;
            for (int i = 1; i < p.length; i++) v[i] = p[i] == int.class ? (Object) (ints++ == 0 && p.length > 3 ? 1 : 0) : "com.android.shell";
            try { m.invoke(wm, v); System.out.println("set by " + m); return; }
            catch (InvocationTargetException e) { System.out.println(m + " failed: " + e.getCause()); }
        }
        for (Method m : wm.getClass().getMethods()) if (m.getName().contains("Component")) System.out.println(m);
    }
}
