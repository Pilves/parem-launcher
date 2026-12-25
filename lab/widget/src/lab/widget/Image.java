package lab.widget;
import android.graphics.Bitmap;
import android.widget.RemoteViews;
public class Image extends Text {
    @Override void fill(RemoteViews v) {
        Bitmap b = Bitmap.createBitmap(300, 150, Bitmap.Config.ARGB_8888);
        b.eraseColor(0xff000000 | (count * 7919 & 0xffffff));
        v.setImageViewBitmap(R.id.i, b);
    }
}
