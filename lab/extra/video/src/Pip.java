package lab.video;

import android.app.PictureInPictureParams;
import android.util.Rational;

/** Goes on in a small window when the user leaves, the way apps did it before Android 12. */
public class Pip extends Plain {
    PictureInPictureParams.Builder params() { return new PictureInPictureParams.Builder().setAspectRatio(new Rational(9, 16)); }
    @Override boolean keeps() { return true; }
    @Override protected void onUserLeaveHint() { say("leave"); say("small " + enterPictureInPictureMode(params().build())); }
    @Override public void onPictureInPictureModeChanged(boolean small, android.content.res.Configuration c) { super.onPictureInPictureModeChanged(small, c); say("mode " + small); }
}
