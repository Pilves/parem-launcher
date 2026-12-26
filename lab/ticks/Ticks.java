package lab.ticks;

import android.app.Activity;
import android.os.Bundle;
import android.view.View;
import android.view.ViewGroup;
import android.widget.ArrayAdapter;
import android.widget.CheckedTextView;
import android.widget.ListView;
import java.util.TreeSet;

/** A plain list to compare with: a tap either marks only its own row, or tells the whole list to read its rows again. */
public class Ticks extends Activity {
    @Override protected void onCreate(Bundle b) {
        super.onCreate(b);
        boolean again = "again".equals(getIntent().getStringExtra("how"));
        TreeSet<Integer> on = new TreeSet<>();
        String[] rows = new String[14];
        for (int i = 0; i < rows.length; i++) rows[i] = "Row " + i;
        ListView list = new ListView(this);
        ArrayAdapter<String> adapter = new ArrayAdapter<String>(this, android.R.layout.simple_list_item_multiple_choice, rows) {
            @Override public View getView(int at, View old, ViewGroup in) {
                CheckedTextView v = (CheckedTextView) super.getView(at, old, in); v.setChecked(on.contains(at)); return v;
            }
        };
        list.setAdapter(adapter);
        list.setOnItemClickListener((parent, view, at, id) -> {
            if (!on.remove(at)) on.add(at);
            if (again) adapter.notifyDataSetChanged(); else ((CheckedTextView) view).setChecked(on.contains(at));
        });
        list.setPadding(0, 400, 0, 0);
        setContentView(list);
    }
}
