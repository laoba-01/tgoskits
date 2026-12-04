#!/bin/sh
set +e

export PATH=/usr/bin:/bin:/sbin:/usr/sbin
export XDG_RUNTIME_DIR=/tmp
export LIBSEAT_BACKEND=noop
export DISPLAY=
export TERM=dumb
chmod 0700 /tmp
rm -f /tmp/wayland-* 2>/dev/null

PASS=0
FAIL=0

pass() { PASS=$((PASS+1)); printf "\033[32m[PASS]\033[0m %s\n" "$*"; }
fail() { FAIL=$((FAIL+1)); printf "\033[31m[FAIL]\033[0m %s\n" "$*"; }
info() { printf "\033[33m[INFO]\033[0m %s\n" "$*"; }
hdr()  { printf "\n\033[1;33m=== %s ===\033[0m\n" "$*"; }

printf '\033[?1000l\033[?1002l\033[?1003l\033[?1006l' 2>/dev/null || true

hdr "L1: Weston compositor (GL renderer / llvmpipe, 214x120)"
[ ! -e /dev/dri/card0 ] && { fail "L1: no DRM device"; exit 1; }

rm -f /tmp/weston.log /tmp/weston-stderr.log
LIBGL_DEBUG=verbose LIBGL_ALWAYS_SOFTWARE=1 /usr/bin/weston \
    --backend=drm-backend.so \
    --renderer=gl \
    --shell=kiosk-shell.so \
    --seat=seat0 \
    --no-config \
    --idle-time=0 \
    --log=/tmp/weston.log \
    >/tmp/weston-stdout.log 2>/tmp/weston-stderr.log &
WESTON_PID=$!

# GL 渲染器 llvmpipe 初始化较慢，给 120s 超时
WAYLAND_TIMEOUT=120
READY=0
for i in $(seq 1 $WAYLAND_TIMEOUT); do
    sleep 1
    DISP=$(ls /tmp/ 2>/dev/null | grep '^wayland-[0-9]*$' | head -1)
    if [ -n "$DISP" ]; then READY=1; break; fi
    if ! kill -0 "$WESTON_PID" 2>/dev/null; then
        fail "L1: Weston exited during init (after ${i}s)"
        echo "=== Weston log (last 30 lines) ==="
        tail -30 /tmp/weston.log 2>&1 || true
        echo "=== Weston stderr ==="
        cat /tmp/weston-stderr.log 2>&1 || true
        echo "DOOMGENERIC_TEST_FAILED"; exit 1
    fi
    [ $((i % 10)) -eq 0 ] && info "L1: waiting for Wayland socket... ${i}s"
done
[ "$READY" -eq 1 ] && pass "L1: Wayland socket /tmp/$DISP" \
    || { fail "L1: no Wayland socket after ${WAYLAND_TIMEOUT}s"; cat /tmp/weston.log 2>&1; echo "DOOMGENERIC_TEST_FAILED"; exit 1; }

export WAYLAND_DISPLAY="$DISP"

hdr "L1.5: EGL/GLES diagnostics"
if command -v eglinfo >/dev/null 2>&1; then
    eglinfo -B >/tmp/eglinfo.log 2>&1
    rc=$?
    # eglinfo exits non-zero when one of several platform probes is
    # unavailable; the GLES report itself is the useful signal.
    if [ "$rc" -eq 0 ] || grep -q "OpenGL ES profile version" /tmp/eglinfo.log; then
        pass "L1.5: eglinfo (rc=$rc)"
    else
        fail "L1.5: eglinfo exited $rc"
    fi
    tail -20 /tmp/eglinfo.log 2>&1 || true
else
    info "L1.5: eglinfo not installed"
fi

hdr "L2: doomgeneric SDL2 Wayland (214x120, software renderer, diagnostic)"
IWAD="/usr/share/games/doom/freedoom2.wad"
if [ ! -f "$IWAD" ]; then
    IWAD="/usr/share/games/doom/freedoom1.wad"
fi

if [ -f "$IWAD" ]; then
    echo "--- starting doomgeneric (SDL2 Wayland, software) ---"
    rm -f /tmp/doomgeneric_sw_stdout.log /tmp/doomgeneric_sw_stderr.log

    export DOOMWADPATH=/usr/share/games/doom
    SDL_RENDER_DRIVER=software \
    SDL_VIDEODRIVER=wayland \
    SDL_AUDIODRIVER=dummy \
    LIBGL_ALWAYS_SOFTWARE=1 \
    SDL_RENDER_VSYNC=1 \
    /usr/bin/doomgeneric \
        -iwad "$IWAD" \
        -nosound \
        >/tmp/doomgeneric_sw_stdout.log 2>/tmp/doomgeneric_sw_stderr.log &
    SW_PID=$!

    sleep 5

    if kill -0 "$SW_PID" 2>/dev/null; then
        info "L2: software renderer alive (pid=$SW_PID)"
        sleep 10
        if kill -0 "$SW_PID" 2>/dev/null; then
            info "L2: software renderer survived 15s"
        else
            wait "$SW_PID" 2>/dev/null
            info "L2: software renderer exited early (exit=$?); diagnostic only"
        fi
        kill "$SW_PID" 2>/dev/null || true
        wait "$SW_PID" 2>/dev/null || true
    else
        wait "$SW_PID" 2>/dev/null
        RC=$?
        case $RC in
            139) info "L2: software renderer SIGSEGV; diagnostic only (GL is the app path)" ;;
            *)   info "L2: software renderer exited early (exit=$RC); diagnostic only" ;;
        esac
    fi

    hdr "L3: doomgeneric SDL2 Wayland (214x120, GL)"
    echo "--- starting doomgeneric (SDL2 Wayland, GL llvmpipe) ---"
    rm -f /tmp/doomgeneric_stdout.log /tmp/doomgeneric_stderr.log

    SDL_RENDER_DRIVER=opengles2 \
    SDL_VIDEODRIVER=wayland \
    SDL_AUDIODRIVER=dummy \
    LIBGL_ALWAYS_SOFTWARE=1 \
    SDL_RENDER_VSYNC=1 \
    /usr/bin/doomgeneric \
        -iwad "$IWAD" \
        -nosound \
        >/tmp/doomgeneric_stdout.log 2>/tmp/doomgeneric_stderr.log &
    DOOM_PID=$!

    sleep 5

    if kill -0 "$DOOM_PID" 2>/dev/null; then
        pass "L3: doomgeneric process alive (pid=$DOOM_PID)"
    else
        wait "$DOOM_PID" 2>/dev/null
        RC=$?
        case $RC in
            139) fail "L3: doomgeneric SIGSEGV" ;;
            *)   fail "L3: doomgeneric exited early (exit=$RC)" ;;
        esac
    fi

    sleep 30

    if kill -0 "$DOOM_PID" 2>/dev/null; then
        pass "L3: doomgeneric survived 35s (pid=$DOOM_PID)"
        kill "$DOOM_PID" 2>/dev/null || true
        wait "$DOOM_PID" 2>/dev/null || true
    else
        wait "$DOOM_PID" 2>/dev/null
        RC=$?
        case $RC in
            139) fail "L3: doomgeneric SIGSEGV" ;;
            *)   fail "L3: doomgeneric exited early (exit=$RC)" ;;
        esac
    fi

    hdr "L4: doomgeneric GL timedemo (demo1)"
    rm -f /tmp/doom_timedemo.out /tmp/doom_timedemo.err
    TIMEOUT_CMD=""
    if command -v timeout >/dev/null 2>&1; then
        TIMEOUT_CMD="timeout 180"
    fi
    SDL_RENDER_DRIVER=opengles2 \
    SDL_VIDEODRIVER=wayland \
    SDL_AUDIODRIVER=dummy \
    LIBGL_ALWAYS_SOFTWARE=1 \
    SDL_RENDER_VSYNC=1 \
    $TIMEOUT_CMD /usr/bin/doomgeneric \
        -iwad "$IWAD" -nosound -timedemo demo1 \
        >/tmp/doom_timedemo.out 2>/tmp/doom_timedemo.err
    rc=$?
    if grep -qE "timed [0-9]+ gametics in [0-9]+ realtics" \
        /tmp/doom_timedemo.err /tmp/doom_timedemo.out; then
        pass "L4: timedemo completed"
        grep -hE "timed [0-9]+ gametics" /tmp/doom_timedemo.err /tmp/doom_timedemo.out | tail -1
    else
        fail "L4: timedemo failed (rc=$rc)"
        tail -20 /tmp/doom_timedemo.err 2>&1
        tail -20 /tmp/doom_timedemo.out 2>&1
    fi
else
    fail "L2: no freedoom IWAD found"
    ls /usr/share/games/doom/ 2>&1
fi

hdr "L3: Diagnostic dump"
echo "--- weston log (last 50 lines) ---"
tail -50 /tmp/weston.log 2>&1 || true
echo "--- weston stderr ---"
cat /tmp/weston-stderr.log 2>&1 || true
echo "--- doomgeneric stderr (raw) ---"
cat /tmp/doomgeneric_stderr.log 2>&1
echo "--- doomgeneric stdout (raw) ---"
cat /tmp/doomgeneric_stdout.log 2>&1
echo "--- doomgeneric software stderr (raw) ---"
cat /tmp/doomgeneric_sw_stderr.log 2>&1
echo "--- doomgeneric software stdout (raw) ---"
cat /tmp/doomgeneric_sw_stdout.log 2>&1
echo "--- doomgeneric timedemo stderr ---"
cat /tmp/doom_timedemo.err 2>&1
echo "--- doomgeneric timedemo stdout ---"
cat /tmp/doom_timedemo.out 2>&1
echo "--- SDL/renderer info ---"
grep -iE 'renderer|error|failed' /tmp/doomgeneric_stderr.log 2>/dev/null || echo "(no renderer info found)"

hdr "Cleanup"
kill "$DOOM_PID" 2>/dev/null || true
kill "$WESTON_PID" 2>/dev/null || true
for i in $(seq 1 5); do
    kill -0 "$WESTON_PID" 2>/dev/null || break
    sleep 1
done
kill -9 "$WESTON_PID" 2>/dev/null || true
wait "$WESTON_PID" 2>/dev/null || true

hdr "SUMMARY"
echo "Passed: $PASS  Failed: $FAIL"
[ "$FAIL" -eq 0 ] && echo "DOOMGENERIC_TEST_PASSED" || echo "DOOMGENERIC_TEST_FAILED"
