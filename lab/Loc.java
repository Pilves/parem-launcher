import android.content.res.Configuration;
import android.os.LocaleList;

/** Sets the phone's languages in order, like Android's own language page. Run as root. */
public class Loc {
    public static void main(String[] a) throws Exception {
        Class.forName("com.android.internal.app.LocalePicker").getMethod("updateLocales", LocaleList.class).invoke(null, LocaleList.forLanguageTags(a[0]));
        System.out.println("languages " + a[0]);
    }
}
