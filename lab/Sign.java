import com.android.apksig.ApkSigner;
import java.io.*;
import java.security.*;
import java.security.cert.X509Certificate;
import java.util.*;

class Sign {
    public static void main(String[] a) throws Exception {
        KeyStore ks = KeyStore.getInstance("PKCS12");
        char[] pw = "android".toCharArray();
        ks.load(new FileInputStream(a[0]), pw);
        var signer = new ApkSigner.SignerConfig.Builder("lab", (PrivateKey) ks.getKey("lab", pw),
                List.of((X509Certificate) ks.getCertificate("lab"))).build();
        Arrays.stream(new File(a[1]).listFiles()).parallel().forEach(f -> {
            try {
                new ApkSigner.Builder(List.of(signer)).setInputApk(f)
                        .setOutputApk(new File(a[2], f.getName())).setMinSdkVersion(29).build().sign();
            } catch (Exception e) { throw new RuntimeException(f.getName(), e); }
        });
    }
}
