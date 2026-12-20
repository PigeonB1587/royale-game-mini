package moe.mivik.inputbox;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.DialogInterface;
import android.util.TypedValue;
import android.widget.EditText;
import android.widget.FrameLayout;
import java.lang.ref.WeakReference;

/** Platform-only replacement for the inputbox Android AAR (no AndroidX/Kotlin). */
public final class InputBox {
    private static WeakReference<Activity> current = new WeakReference<>(null);

    private InputBox() {}

    public static synchronized void setActivity(Activity activity) {
        current = new WeakReference<>(activity);
    }

    public static synchronized void clearActivity(Activity activity) {
        if (current.get() == activity) {
            current = new WeakReference<>(null);
        }
    }

    private static synchronized Activity getActivity() {
        return current.get();
    }

    public static native void inputCallback(long callback, String text);

    private static final class Callback {
        private final long pointer;
        private boolean sent;

        Callback(long pointer) {
            this.pointer = pointer;
        }

        synchronized void send(String text) {
            if (sent) return;
            sent = true;
            inputCallback(pointer, text);
        }
    }

    public static String showInput(
        long callback,
        String title,
        String prompt,
        String defaultText,
        String okLabel,
        String cancelLabel,
        String mode,
        boolean autoWrap,
        boolean scrollToEnd
    ) {
        Activity activity = getActivity();
        if (activity == null) return "no active activity";
        Callback state = new Callback(callback);
        try {
            activity.runOnUiThread(() -> showDialog(
                activity,
                state,
                title,
                prompt,
                defaultText,
                okLabel,
                cancelLabel,
                mode,
                autoWrap
            ));
        } catch (RuntimeException error) {
            state.send(null);
        }
        return null;
    }

    private static void showDialog(
        Activity activity,
        Callback state,
        String title,
        String prompt,
        String defaultText,
        String okLabel,
        String cancelLabel,
        String mode,
        boolean autoWrap
    ) {
        if (activity.isFinishing() || activity.isDestroyed()) {
            state.send(null);
            return;
        }
        try {
            EditText input = new EditText(activity);
            input.setText(defaultText);
            switch (mode) {
                case "password":
                    input.setInputType(129);
                    break;
                case "multiline":
                    input.setInputType(autoWrap ? 131073 : 131217);
                    if (!autoWrap) {
                        input.setHorizontallyScrolling(true);
                        input.setMaxLines(10);
                    }
                    input.setMinLines(3);
                    input.setGravity(48);
                    break;
                case "text":
                default:
                    input.setInputType(1);
                    break;
            }
            if (prompt != null) input.setHint(prompt);

            FrameLayout frame = new FrameLayout(activity);
            int padding = (int) TypedValue.applyDimension(
                TypedValue.COMPLEX_UNIT_DIP,
                5.0f,
                activity.getResources().getDisplayMetrics()
            );
            frame.setPadding(padding, padding, padding, padding);
            frame.addView(
                input,
                new FrameLayout.LayoutParams(
                    FrameLayout.LayoutParams.MATCH_PARENT,
                    FrameLayout.LayoutParams.WRAP_CONTENT
                )
            );

            AlertDialog.Builder builder = new AlertDialog.Builder(activity);
            builder.setTitle(title);
            builder.setView(frame);
            builder.setNegativeButton(cancelLabel, (dialog, which) -> state.send(null));
            builder.setPositiveButton(okLabel, (dialog, which) ->
                state.send(String.valueOf(input.getText()))
            );
            builder.setCancelable(true);
            AlertDialog dialog = builder.create();
            dialog.setOnDismissListener((DialogInterface ignored) -> state.send(null));
            dialog.show();
        } catch (RuntimeException error) {
            state.send(null);
        }
    }
}
