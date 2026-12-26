package lab.widgets;
import android.content.Intent;
import android.widget.*;
public class Rows extends RemoteViewsService {
    @Override public RemoteViewsFactory onGetViewFactory(Intent intent) {
        final String pkg = getPackageName();
        return new RemoteViewsFactory() {
            public void onCreate() {} public void onDataSetChanged() {} public void onDestroy() {}
            public int getCount() { return 40; }
            public RemoteViews getViewAt(int n) {
                RemoteViews v = new RemoteViews(pkg, R.layout.row);
                v.setTextViewText(R.id.text, "Row " + (n + 1));
                v.setOnClickFillInIntent(R.id.row, new Intent().putExtra("id", -n - 1));
                return v;
            }
            public RemoteViews getLoadingView() { return null; }
            public int getViewTypeCount() { return 1; } public long getItemId(int n) { return n; } public boolean hasStableIds() { return true; }
        };
    }
}
