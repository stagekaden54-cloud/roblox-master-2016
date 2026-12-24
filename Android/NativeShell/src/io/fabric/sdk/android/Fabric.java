package io.fabric.sdk.android;

import android.content.Context;

/** Compile stub. The original Fabric Maven artifacts are no longer published. */
public final class Fabric {
    private Fabric() {}

    public static void with(Context context, Object... kits) {
        // Intentionally empty: crash upload is disabled for studWorks builds.
    }
}
