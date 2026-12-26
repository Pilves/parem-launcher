import java.util.Locale;

/** Runs as root: changes the phone's language the way Settings does. */
public class Loc {
    public static void main(String[] a) throws Exception {
        try { Class.forName("com.android.internal.app.LocalePicker").getMethod("updateLocale", Locale.class).invoke(null, Locale.forLanguageTag(a[0])); }
        catch (java.lang.reflect.InvocationTargetException e) { System.out.println("failed: " + e.getCause()); }
        System.out.println("done " + a[0]);
        System.exit(0);
    }
}
