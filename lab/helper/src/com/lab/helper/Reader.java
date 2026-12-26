package com.lab.helper;

import android.accessibilityservice.AccessibilityService;
import android.accessibilityservice.GestureDescription;
import android.content.BroadcastReceiver;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.graphics.Path;
import android.graphics.Rect;
import android.util.Base64;
import android.util.DisplayMetrics;
import android.util.Log;
import android.view.WindowManager;
import android.view.accessibility.AccessibilityEvent;
import android.view.accessibility.AccessibilityNodeInfo;
import android.view.accessibility.AccessibilityWindowInfo;
import org.json.JSONArray;
import org.json.JSONObject;

/** Reads the screen and runs lists of queries without going back to the computer. */
public class Reader extends AccessibilityService {
    private volatile String toast = "";
    private String target = "";
    private BroadcastReceiver commands;

    @Override public void onAccessibilityEvent(AccessibilityEvent event) {
        if (event.getEventType() == AccessibilityEvent.TYPE_NOTIFICATION_STATE_CHANGED && String.valueOf(event.getClassName()).contains("Toast"))
            toast += event.getText();
    }
    @Override public void onInterrupt() { }

    @Override protected void onServiceConnected() {
        if (commands != null) return;
        commands = new BroadcastReceiver() {
            @Override public void onReceive(Context context, Intent intent) {
                try {
                    if ("lab.DUMP".equals(intent.getAction())) {
                        setResultData(encode(dump(true).toString()));
                    } else if ("lab.TEXT".equals(intent.getAction())) {
                        String text = decode(intent.getStringExtra("t"));
                        new Thread(() -> type(text, true, 60)).start();
                        setResultData("ok");
                    } else if ("lab.PING".equals(intent.getAction())) {
                        setResultData("up " + (Keys.self != null) + " " + Keys.client());
                    } else if ("lab.RACE".equals(intent.getAction())) {
                        String id = intent.getStringExtra("id"), home = intent.getStringExtra("home"), app = intent.getStringExtra("app");
                        String one = intent.getStringExtra("delay"); boolean typing = "1".equals(intent.getStringExtra("type")), again = "1".equals(intent.getStringExtra("again"));
                        new Thread(() -> { if (one == null) race(id, home, app); else once(id, home, app, Integer.parseInt(one), typing, again); }).start();
                        setResultData("ok");
                    } else if ("lab.DO".equals(intent.getAction())) {
                        String id = intent.getStringExtra("id");
                        JSONArray list = new JSONArray(decode(intent.getStringExtra("q")));
                        new Thread(() -> steps(id, list)).start();
                        setResultData("ok");
                    } else if ("lab.GET".equals(intent.getAction())) {
                        PendingResult later = goAsync();
                        String url = decode(intent.getStringExtra("u"));
                        new Thread(() -> { later.setResultData(encode(get(url))); later.finish(); }).start();
                    } else if ("lab.LAST".equals(intent.getAction())) {
                        setResultData(encode(String.valueOf(Catch.last)));
                        Catch.last = null;
                    } else {
                        JSONArray items = new JSONArray(decode(intent.getStringExtra("q")));
                        target = intent.getStringExtra("pkg");
                        String id = intent.getStringExtra("id");
                        new Thread(() -> batch(id, items)).start();
                        setResultData("ok");
                    }
                } catch (Exception e) { setResultData("error " + e); }
            }
        };
        IntentFilter filter = new IntentFilter("lab.DUMP");
        filter.addAction("lab.TEXT"); filter.addAction("lab.PING"); filter.addAction("lab.RUN"); filter.addAction("lab.LAST"); filter.addAction("lab.GET"); filter.addAction("lab.RACE"); filter.addAction("lab.DO");
        registerReceiver(commands, filter);
    }
    @Override public void onDestroy() { if (commands != null) unregisterReceiver(commands); super.onDestroy(); }

    static String encode(String s) { return Base64.encodeToString(s.getBytes(java.nio.charset.StandardCharsets.UTF_8), Base64.NO_WRAP); }
    static String decode(String s) { return new String(Base64.decode(s, Base64.DEFAULT), java.nio.charset.StandardCharsets.UTF_8); }
    static void nap(long ms) { try { Thread.sleep(ms); } catch (InterruptedException ignored) { } }

    /** The same plain platform request as any app, with the reason when it fails. */
    private static String get(String url) {
        StringBuilder out = new StringBuilder();
        try {
            java.net.HttpURLConnection c = (java.net.HttpURLConnection) new java.net.URL(url).openConnection();
            c.setConnectTimeout(8000); c.setReadTimeout(8000);
            out.append(c.getResponseCode()).append(" from ").append(c.getURL());
            c.disconnect();
        } catch (Throwable t) { for (Throwable e = t; e != null; e = e.getCause()) out.append(e).append(" <- "); }
        try {
            java.security.KeyStore store = java.security.KeyStore.getInstance("AndroidCAStore"); store.load(null);
            int all = 0; StringBuilder found = new StringBuilder();
            for (String a : java.util.Collections.list(store.aliases())) {
                all++;
                String name = ((java.security.cert.X509Certificate) store.getCertificate(a)).getSubjectX500Principal().getName();
                if (name.contains("Sectigo")) found.append(" [").append(name).append("]");
            }
            out.append(" | trusted roots ").append(all).append(", Sectigo:").append(found);
        } catch (Throwable t) { out.append(t); }
        return out.toString();
    }

    private AccessibilityNodeInfo root(String pkg) {
        for (AccessibilityWindowInfo w : getWindows()) {
            AccessibilityNodeInfo r = w.getRoot();
            if (r != null && pkg.contentEquals(String.valueOf(r.getPackageName()))) return r;
        }
        return null;
    }

    private JSONArray dump(boolean all) throws Exception {
        JSONArray out = new JSONArray();
        for (AccessibilityWindowInfo w : getWindows()) {
            if (!all && w.getType() != AccessibilityWindowInfo.TYPE_APPLICATION) continue;
            AccessibilityNodeInfo r = w.getRoot();
            if (r != null) walk(r, out, false);
        }
        return out;
    }

    private void walk(AccessibilityNodeInfo n, JSONArray out, boolean list) throws Exception {
        if (!n.isVisibleToUser()) return;
        Rect b = new Rect(); n.getBoundsInScreen(b);
        JSONObject o = new JSONObject();
        o.put("text", n.getText() == null ? "" : n.getText().toString());
        o.put("content-desc", n.getContentDescription() == null ? "" : n.getContentDescription().toString());
        o.put("class", String.valueOf(n.getClassName()));
        o.put("package", String.valueOf(n.getPackageName()));
        o.put("clickable", String.valueOf(n.isClickable()));
        o.put("checked", String.valueOf(n.isChecked()));
        o.put("focused", String.valueOf(n.isFocused()));
        o.put("scrollable", String.valueOf(n.isScrollable()));
        o.put("hint", n.isShowingHintText());
        o.put("list", list);
        o.put("bounds", "[" + b.left + "," + b.top + "][" + b.right + "," + b.bottom + "]");
        out.put(o);
        boolean inner = list || String.valueOf(n.getClassName()).endsWith("ListView");
        for (int i = 0; i < n.getChildCount(); i++) {
            AccessibilityNodeInfo c = n.getChild(i);
            if (c != null) walk(c, out, inner);
        }
    }

    private static AccessibilityNodeInfo first(AccessibilityNodeInfo n, String cls) {
        if (n == null) return null;
        if (String.valueOf(n.getClassName()).endsWith(cls)) return n;
        for (int i = 0; i < n.getChildCount(); i++) {
            AccessibilityNodeInfo hit = first(n.getChild(i), cls);
            if (hit != null) return hit;
        }
        return null;
    }

    private boolean field() {
        AccessibilityNodeInfo r = root(target);
        AccessibilityNodeInfo f = first(r, "EditText");
        return f != null && f.isFocused() && target.equals(Keys.client());
    }

    private void swipeUp() {
        DisplayMetrics m = new DisplayMetrics();
        ((WindowManager) getSystemService(WINDOW_SERVICE)).getDefaultDisplay().getRealMetrics(m);
        Path p = new Path(); p.moveTo(m.widthPixels * .5f, m.heightPixels * .8f); p.lineTo(m.widthPixels * .5f, m.heightPixels * .3f);
        dispatchGesture(new GestureDescription.Builder().addStroke(new GestureDescription.StrokeDescription(p, 0, 250)).build(), null, null);
    }

    private boolean open() {
        for (int i = 0; i < 4; i++) {
            if (field()) return true;
            performGlobalAction(GLOBAL_ACTION_HOME); nap(700);
            swipeUp();
            for (int j = 0; j < 12 && !field(); j++) nap(150);
        }
        return field();
    }

    /** Returns how many characters went in before the field went away. */
    private int type(String text, boolean clear, int gap) {
        if (clear) Keys.on(in -> in.deleteSurroundingText(1000, 1000));
        int typed = 0;
        for (int i = 0; i < text.length(); ) {
            int cp = text.codePointAt(i);
            String one = new String(Character.toChars(cp));
            i += one.length();
            if (!target.isEmpty() && !target.equals(Keys.client())) return typed;
            if (!Keys.on(in -> in.commitText(one, 1))) return typed;
            typed = i;
            nap(gap);
        }
        return typed;
    }

    private void read(JSONObject out) throws Exception {
        AccessibilityNodeInfo r = root(target);
        if (r == null) { out.put("away", true); return; }
        JSONArray nodes = new JSONArray(); walk(r, nodes, false);
        JSONArray rows = new JSONArray(); JSONArray tips = new JSONArray();
        for (int i = 0; i < nodes.length(); i++) {
            JSONObject n = nodes.getJSONObject(i);
            String text = n.getString("text"), cls = n.getString("class");
            if (cls.endsWith("EditText")) { out.put("field", n.getBoolean("hint") ? "" : text); if (n.getBoolean("hint")) out.put("hint", text); }
            else if (n.getBoolean("list")) { if (!text.isEmpty()) rows.put(text); }
            else if (!text.isEmpty() && !text.equals("×")) tips.put(text + (n.getString("clickable").equals("true") ? "" : " [not tappable]"));
        }
        out.put("tip", tips); out.put("rows", rows);
    }

    private AccessibilityNodeInfo byText(AccessibilityNodeInfo n, String text, boolean tip) {
        if (n == null) return null;
        String cls = String.valueOf(n.getClassName());
        String own = n.getText() == null ? "" : n.getText().toString();
        if (tip ? cls.endsWith("TextView") && !own.isEmpty() && !own.equals("×") : own.equals(text) && !cls.endsWith("EditText")) return n;
        if (tip && cls.endsWith("ListView")) return null;
        for (int i = 0; i < n.getChildCount(); i++) {
            AccessibilityNodeInfo hit = byText(n.getChild(i), text, tip);
            if (hit != null) return hit;
        }
        return null;
    }

    private String front() {
        AccessibilityNodeInfo r = getRootInActiveWindow();
        return r == null ? "?" : String.valueOf(r.getPackageName());
    }

    private String clip() {
        String[] out = {""};
        Keys.on(in -> {
            ClipData c = ((ClipboardManager) Keys.self.getSystemService(CLIPBOARD_SERVICE)).getPrimaryClip();
            if (c != null && c.getItemCount() > 0) out[0] = String.valueOf(c.getItemAt(0).getText());
            return true;
        });
        return out[0];
    }

    private void batch(String id, JSONArray items) {
        int lost = 0;
        for (int i = 0; i < items.length() && lost < 3; i++) {
            JSONObject out = new JSONObject();
            try {
                JSONObject item = items.getJSONObject(i);
                String q = item.getString("q"), act = item.optString("act");
                out.put("i", i); out.put("q", q);
                if (!open()) { lost++; out.put("error", "no search field, front is " + front()); say(id, out); continue; }
                lost = 0;
                Catch.last = null; toast = "";
                int typed = item.optBoolean("paste") ? paste(q) : type(q, true, item.optInt("gap", 45));
                nap(item.optInt("wait", 330));
                if (typed < q.length()) out.put("typed", q.substring(0, typed));
                read(out);
                boolean stayed = target.equals(front());
                if (!stayed) nap(1500);
                if (stayed && !act.isEmpty()) {
                    if (act.equals("enter")) Keys.on(in -> in.performEditorAction(3));
                    else {
                        AccessibilityNodeInfo n = byText(root(target), act, act.equals("tip"));
                        while (n != null && !act.equals("tip") && !n.isClickable()) n = n.getParent();
                        if (n == null || !n.performAction(AccessibilityNodeInfo.ACTION_CLICK)) out.put("acted", false);
                    }
                    nap(item.optInt("after", 900));
                    if (act.equals("enter") || act.equals("tip")) out.put("clip", clip());
                }
                out.put("front", front());
                if (Catch.last != null) out.put("got", Catch.last);
                if (!toast.isEmpty()) out.put("toast", toast);
            } catch (Exception e) { try { out.put("error", e.toString()); } catch (Exception ignored) { } }
            say(id, out);
        }
        Log.i("LABOUT", id + " END");
    }

    /** One cold start, from the search field or from here, with Home pressed after the delay. */
    private void once(String id, String home, String app, int delay, boolean typing, boolean again) {
        JSONObject out = new JSONObject();
        try {
            choose(home, app, typing, out); out.put("t0", android.os.SystemClock.uptimeMillis());
            nap(delay); performGlobalAction(GLOBAL_ACTION_HOME); nap(2300);
            out.put("delay", delay).put("shown", root(home) != null).put("front", front());
            if (root(home) == null && home.equals(front())) { performGlobalAction(GLOBAL_ACTION_HOME); nap(2000); out.put("stuck", root(home) == null); }
            if (again) {
                choose(home, app, typing, out);
                for (int i = 0; i < 80 && root(app) == null; i++) nap(100);
                nap(500); out.put("again", root(app) != null).put("again front", front());
                performGlobalAction(GLOBAL_ACTION_HOME); nap(1500); out.put("home after", root(home) != null);
            }
        } catch (Exception e) { try { out.put("error", e.toString()); } catch (Exception ignored) { } }
        say(id, out); Log.i("LABOUT", id + " END");
    }

    /** A short script with exact pauses. "see" says which windows are on the display. */
    private void steps(String id, JSONArray list) {
        for (int i = 0; i < list.length(); i++) {
            JSONObject out = new JSONObject();
            try {
                String[] w = list.getString(i).split(" ", 2);
                if (w[0].equals("nap")) nap(Long.parseLong(w[1]));
                else if (w[0].equals("home")) performGlobalAction(GLOBAL_ACTION_HOME);
                else if (w[0].equals("recents")) performGlobalAction(GLOBAL_ACTION_RECENTS);
                else if (w[0].equals("start")) startActivity(new Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER)
                    .setComponent(android.content.ComponentName.unflattenFromString(w[1])).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_RESET_TASK_IF_NEEDED));
                else if (w[0].equals("see")) {
                    JSONArray windows = new JSONArray();
                    for (AccessibilityWindowInfo v : getWindows()) {
                        AccessibilityNodeInfo r = v.getRoot(); if (r == null || v.getType() != AccessibilityWindowInfo.TYPE_APPLICATION) continue;
                        Rect b = new Rect(); v.getBoundsInScreen(b);
                        windows.put(r.getPackageName() + (v.isInPictureInPictureMode() ? " small " : " ") + b.toShortString());
                    }
                    say(id, out.put("see", w[1]).put("front", front()).put("windows", windows));
                } else throw new IllegalArgumentException(w[0]);
            } catch (Exception e) { try { say(id, out.put("error", e.toString())); } catch (Exception ignored) { } }
        }
        Log.i("LABOUT", id + " END");
    }

    private void choose(String home, String app, boolean typing, JSONObject out) throws Exception {
        if (typing) { target = home; out.put("open", open()); Keys.on(in -> in.commitText("files", 1)); }
        else startActivity(getPackageManager().getLaunchIntentForPackage(app).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
    }

    /** Opens an app and presses Home shortly after. Says whether the home screen is really on the display. */
    private void race(String id, String home, String app) {
        for (int turn = 0; turn < 26; turn++) {
            int delay = 100 + (turn % 13) * 90;
            JSONObject out = new JSONObject();
            try {
                performGlobalAction(GLOBAL_ACTION_HOME); nap(1200);
                boolean before = root(home) != null;
                startActivity(getPackageManager().getLaunchIntentForPackage(app).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
                nap(delay); performGlobalAction(GLOBAL_ACTION_HOME); nap(2600);
                out.put("delay", delay).put("before", before).put("shown", root(home) != null).put("front", front());
                if (root(home) == null && home.equals(front())) {
                    performGlobalAction(GLOBAL_ACTION_HOME); nap(2000); out.put("after another Home", root(home) != null);
                    out.put("stuck", root(home) == null);
                    if (root(home) == null) { say(id, out); Log.i("LABOUT", id + " END"); return; }
                }
            } catch (Exception e) { try { out.put("error", e.toString()); } catch (Exception ignored) { } }
            say(id, out);
        }
        Log.i("LABOUT", id + " END");
    }

    private int paste(String text) {
        Keys.on(in -> in.deleteSurroundingText(1000, 1000));
        return Keys.on(in -> in.commitText(text, 1)) ? text.length() : 0;
    }

    private void say(String id, JSONObject out) {
        String s = encode(out.toString());
        int part = 0;
        for (int at = 0; at < s.length(); at += 3000)
            Log.i("LABOUT", id + " " + (part++) + (at + 3000 >= s.length() ? " LAST " : " MORE ") + s.substring(at, Math.min(s.length(), at + 3000)));
    }
}
