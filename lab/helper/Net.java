import java.net.URL;
import javax.net.ssl.HttpsURLConnection;

/** Opens each address with the phone's own trusted certificates. */
public class Net {
    public static void main(String[] urls) {
        for (String u : urls) {
            String r;
            try {
                HttpsURLConnection c = (HttpsURLConnection) new URL(u).openConnection();
                c.setConnectTimeout(10000); c.setReadTimeout(10000);
                r = "HTTP " + c.getResponseCode();
            } catch (Throwable e) {
                StringBuilder b = new StringBuilder();
                for (Throwable t = e; t != null; t = t.getCause()) b.append(t.getClass().getSimpleName()).append(": ").append(t.getMessage()).append(" <- ");
                r = b.toString();
            }
            System.out.println(u + " => " + r);
        }
        System.exit(0);
    }
}
