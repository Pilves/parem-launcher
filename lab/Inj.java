import android.os.SystemClock;
import android.view.*;
import java.lang.reflect.Method;

/** Timed touches and keys from one process, so gaps of a few ms are real. */
public class Inj {
    static Object im;
    static Method inject;

    static void send(InputEvent e) throws Exception { inject.invoke(im, e, 0); }

    static void touch(long down, int action, float x, float y) throws Exception {
        MotionEvent e = MotionEvent.obtain(down, SystemClock.uptimeMillis(), action, x, y, 1f, 1f, 0, 1f, 1f, 0, 0);
        e.setSource(InputDevice.SOURCE_TOUCHSCREEN);
        send(e);
    }

    static void swipe(float x1, float y1, float x2, float y2, long ms) throws Exception {
        long down = SystemClock.uptimeMillis();
        touch(down, 0, x1, y1);
        while (true) {
            Thread.sleep(8);
            long t = SystemClock.uptimeMillis() - down;
            if (t >= ms) break;
            float f = (float) t / ms;
            touch(down, 2, x1 + (x2 - x1) * f, y1 + (y2 - y1) * f);
        }
        touch(down, 2, x2, y2);
        touch(down, 1, x2, y2);
    }

    static void key(int code) throws Exception {
        long t = SystemClock.uptimeMillis();
        for (int a = 0; a < 2; a++)
            send(new KeyEvent(t, SystemClock.uptimeMillis(), a, code, 0, 0, KeyCharacterMap.VIRTUAL_KEYBOARD, 0,
                    KeyEvent.FLAG_FROM_SYSTEM, InputDevice.SOURCE_KEYBOARD));
    }

    public static void main(String[] a) throws Exception {
        Class<?> c;
        try { c = Class.forName("android.hardware.input.InputManagerGlobal"); }
        catch (ClassNotFoundException e) { c = Class.forName("android.hardware.input.InputManager"); }
        Method get = c.getDeclaredMethod("getInstance");
        get.setAccessible(true);
        im = get.invoke(null);
        inject = c.getMethod("injectInputEvent", InputEvent.class, int.class);
        for (int i = 0; i < a.length; ) {
            if (!a[i].equals("w")) System.out.println(a[i] + " " + SystemClock.uptimeMillis());
            switch (a[i]) {
                case "s": swipe(f(a[i + 1]), f(a[i + 2]), f(a[i + 3]), f(a[i + 4]), Long.parseLong(a[i + 5])); i += 6; break;
                case "t": swipe(f(a[i + 1]), f(a[i + 2]), f(a[i + 1]), f(a[i + 2]), 30); i += 3; break;
                case "k": key(Integer.parseInt(a[i + 1])); i += 2; break;
                case "w": Thread.sleep(Long.parseLong(a[i + 1])); i += 2; break;
                default: throw new IllegalArgumentException(a[i]);
            }
        }
        Thread.sleep(30);
        System.out.println("done " + SystemClock.uptimeMillis());
    }

    static float f(String s) { return Float.parseFloat(s); }
}
