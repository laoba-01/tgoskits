#!/bin/sh
set -eu

apk_add_with_retry() {
    attempt=1
    max_attempts=3
    retry_delay_seconds="${STARRY_APK_RETRY_DELAY_SECONDS:-5}"

    while ! apk add "$@"; do
        if [ "$attempt" -ge "$max_attempts" ]; then
            echo "apk add failed after $attempt attempts" >&2
            return 1
        fi

        echo "apk add failed on attempt $attempt; retrying" >&2
        if [ "$retry_delay_seconds" -gt 0 ]; then
            sleep "$((retry_delay_seconds * attempt))"
        fi
        attempt="$((attempt + 1))"
    done
}

case ",${STARRY_GROUPED_C_SUBCASES:-}," in
    *,apk-curl-equivalence,*)
        apk_add_with_retry curl
        test -x "$STARRY_STAGING_ROOT/usr/bin/curl"
        ;;
esac

case ",${STARRY_GROUPED_C_SUBCASES:-}," in
    *,ltp-syscalls,*|*,test-vfat-mount,*)
        apk_add_with_retry e2fsprogs
        test -x "$STARRY_STAGING_ROOT/sbin/mkfs.ext4"
        ;;
esac

case ",${STARRY_GROUPED_C_SUBCASES:-}," in
    *,alsa-pcm,*)
        IFS= read -r staging_arch < "$STARRY_STAGING_ROOT/etc/apk/arch"
        if [ "$staging_arch" = x86_64 ]; then
            if [ ! -f "$STARRY_STAGING_ROOT/usr/include/sound/asound.h" ]; then
                apk_add_with_retry linux-headers
            fi
            test -f "$STARRY_STAGING_ROOT/usr/include/sound/asound.h"
        fi
        ;;
esac

case ",${STARRY_GROUPED_C_SUBCASES:-}," in
    *harness-matrix-fake*|*harness-matrix-claude-code*|*harness-matrix-codex-cli*|*harness-matrix-dsh*)
        echo "[harness-prebuild] HIT subcases=[${STARRY_GROUPED_C_SUBCASES:-}]"
        harness_src="${HARNESS_SRC_DIR:-$PWD/apps/starry/harness-suite}"
        harness_musl="${HARNESS_MUSL_DIR:-$harness_src/runner/target/x86_64-unknown-linux-musl/debug}"
        install -d "$STARRY_CASE_OVERLAY_DIR/opt/harness"
        install -d "$STARRY_CASE_OVERLAY_DIR/opt/harness-cli"
        install -d "$STARRY_STAGING_ROOT/tmp/harness-out"
        install -m 755 "$harness_musl/harness-suite" "$STARRY_CASE_OVERLAY_DIR/opt/harness/harness-suite"
        install -m 755 "$harness_musl/fake-agent" "$STARRY_CASE_OVERLAY_DIR/opt/harness/fake-agent"
        cp -a "$harness_src/agents.json" "$STARRY_CASE_OVERLAY_DIR/opt/harness/agents.json"
        cp -a "$harness_src/adapters" "$STARRY_CASE_OVERLAY_DIR/opt/harness/adapters"
        # D5's script speaks curl; it must exist at runtime, i.e. in the overlay.
        apk_wrap=$(command -v apk)
        echo "[harness-prebuild] apk wrapper: $apk_wrap"
        sed "s|--root '$STARRY_STAGING_ROOT'|--root '$STARRY_CASE_OVERLAY_DIR'|g" "$apk_wrap" > /tmp/apk-overlay.sh
        sh /tmp/apk-overlay.sh --usermode --initdb add curl
        echo "[harness-prebuild] overlay staged:"
        ls -la "$STARRY_CASE_OVERLAY_DIR/opt/harness" "$STARRY_CASE_OVERLAY_DIR/usr/bin" 2>&1 | head -12
        ;;
esac

case ",${STARRY_GROUPED_C_SUBCASES:-}," in
    *harness-matrix-claude-code*)
        claude_bin="${HARNESS_CLAUDE_BIN:-$PWD/../../../../../target/claude-code/assets/2.1.331/claude}"
        install -m 755 "$claude_bin" "$STARRY_CASE_OVERLAY_DIR/opt/harness-cli/claude"
        ;;
esac

case ",${STARRY_GROUPED_C_SUBCASES:-}," in
    *harness-matrix-codex-cli*)
        codex_bin="${HARNESS_CODEX_BIN:-$HOME/harness-cli/codex}"
        install -m 755 "$codex_bin" "$STARRY_CASE_OVERLAY_DIR/opt/harness-cli/codex"
        ;;
esac

case ",${STARRY_GROUPED_C_SUBCASES:-}," in
    *harness-matrix-dsh*)
        dsh_modules="${HARNESS_DSH_DIR:-$HOME/harness-cli/dsh-app/node_modules}"
        install -d "$STARRY_CASE_OVERLAY_DIR/opt/dsh"
        install -d "$STARRY_CASE_OVERLAY_DIR/opt/harness-cli"
        cp -a "$dsh_modules" "$STARRY_CASE_OVERLAY_DIR/opt/dsh/"
        printf '#!/bin/sh\nexec /usr/bin/node /opt/dsh/node_modules/@deepseek-ai/dsh/lib/bin.js "$@"\n' > "$STARRY_CASE_OVERLAY_DIR/opt/harness-cli/dsh"
        chmod 755 "$STARRY_CASE_OVERLAY_DIR/opt/harness-cli/dsh"
        ;;
esac
