import android.content.Context;
import android.os.Looper;
import java.net.URL;
import java.security.cert.X509Certificate;
import javax.net.ssl.HttpsURLConnection;
import javax.net.ssl.SSLContext;
import javax.net.ssl.TrustManager;

/** Reads the network rules packed in an installed app and uses them for real requests. */
public class Nsc {
    public static void main(String[] args) throws Exception {
        Looper.prepareMainLooper();
        Class<?> thread = Class.forName("android.app.ActivityThread");
        Context system = (Context) thread.getMethod("getSystemContext").invoke(thread.getMethod("systemMain").invoke(null));
        String base = "android.security.net.config.";
        Class<?> application = Class.forName(base + "ApplicationConfig");
        Object config = application.getConstructor(Class.forName(base + "ConfigSource"))
            .newInstance(Class.forName(base + "ManifestConfigSource").getConstructor(Context.class).newInstance(system.createPackageContext(args[0], 0)));
        System.out.println("cleartext in general " + application.getMethod("isCleartextTrafficPermitted").invoke(config));
        SSLContext tls = SSLContext.getInstance("TLS");
        tls.init(null, new TrustManager[] {(TrustManager) application.getMethod("getTrustManager").invoke(config)}, null);
        for (int i = 1; i < args.length; i++) {
            URL url = new URL(args[i]); String host = url.getHost();
            Object rules = application.getMethod("getConfigForHostname", String.class).invoke(config, host);
            int all = 0; StringBuilder own = new StringBuilder();
            for (Object anchor : (java.util.Set<?>) rules.getClass().getMethod("getTrustAnchors").invoke(rules)) {
                all++;
                String name = ((X509Certificate) anchor.getClass().getField("certificate").get(anchor)).getSubjectX500Principal().getName();
                if (name.contains("Sectigo Public Server Authentication Root E46")) own.append(" E46");
            }
            String reply;
            try {
                HttpsURLConnection c = (HttpsURLConnection) url.openConnection();
                c.setSSLSocketFactory(tls.getSocketFactory()); c.setConnectTimeout(10000); c.setReadTimeout(10000); reply = "HTTP " + c.getResponseCode();
            } catch (Throwable e) { while (e.getCause() != null) e = e.getCause(); reply = String.valueOf(e); }
            System.out.println(host + " cleartext " + application.getMethod("isCleartextTrafficPermitted", String.class).invoke(config, host) + " roots " + all + own + " => " + reply);
        }
        System.exit(0);
    }
}
