package lab;

import android.content.*;

/** A store must have this receiver before Android lets its apps be archived. */
public class Restore extends BroadcastReceiver {
    @Override public void onReceive(Context c, Intent i) { android.util.Log.i("LabStore", "restore asked: " + i.getExtras()); }
}
