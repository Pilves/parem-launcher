package lab.video;

/** Lets Android make the window small by itself, as apps do since Android 12. */
public class Auto extends Pip {
    @Override protected void onCreate(android.os.Bundle state) {
        super.onCreate(state);
        if (android.os.Build.VERSION.SDK_INT >= 31) setPictureInPictureParams(params().setAutoEnterEnabled(true).build());
    }
    @Override protected void onUserLeaveHint() { say("leave"); }
}
