package lab;

import java.lang.reflect.Method;

/** Run with app_process as root: Prof quiet USER on|off, or Prof state USER. */
public class Prof {
    public static void main(String[] a) throws Exception {
        Object b = Class.forName("android.os.ServiceManager").getMethod("getService", String.class).invoke(null, "user");
        Object um = Class.forName("android.os.IUserManager$Stub").getMethod("asInterface", android.os.IBinder.class).invoke(null, b);
        int user = Integer.parseInt(a[1]);
        for (Method m : um.getClass().getMethods()) {
            Class<?>[] t = m.getParameterTypes();
            if (a[0].equals("quiet") && m.getName().equals("requestQuietModeEnabled")) {
                Object[] v = new Object[t.length];
                for (int i = 0; i < t.length; i++)
                    v[i] = t[i] == String.class ? "com.android.shell" : t[i] == boolean.class ? (Object) a[2].equals("on") : t[i] == int.class ? (Object) (i == 2 ? user : 0) : null;
                System.out.println("request " + m.invoke(um, v));
            }
        }
        System.out.println("quiet " + um.getClass().getMethod("isQuietModeEnabled", int.class).invoke(um, user));
    }
}
