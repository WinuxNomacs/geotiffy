# Real input through XTest into the Geotiffy window, at points of the window: press-x11.py size <width> <height> |
# click <x> <y> | drag <x> <y> <dx> <dy> | wheel <x> <y> <notches, positive nearer> | key <keysym name>. Needs libX11 and libXtst.
import ctypes as c, sys, time
X = c.CDLL("libX11.so.6"); T = c.CDLL("libXtst.so.6"); V = c.c_void_p; L = c.c_ulong
X.XOpenDisplay.restype = V; X.XDefaultRootWindow.argtypes = [V]; X.XDefaultRootWindow.restype = L
X.XQueryTree.argtypes = [V, L, c.POINTER(L), c.POINTER(L), c.POINTER(c.POINTER(L)), c.POINTER(c.c_uint)]
X.XFetchName.argtypes = [V, L, c.POINTER(c.c_char_p)]
X.XTranslateCoordinates.argtypes = [V, L, L, c.c_int, c.c_int, c.POINTER(c.c_int), c.POINTER(c.c_int), c.POINTER(L)]
X.XStringToKeysym.argtypes = [c.c_char_p]; X.XStringToKeysym.restype = L
X.XKeysymToKeycode.argtypes = [V, L]; X.XKeysymToKeycode.restype = c.c_ubyte
X.XFlush.argtypes = [V]
T.XTestFakeMotionEvent.argtypes = [V, c.c_int, c.c_int, c.c_int, L]
T.XTestFakeButtonEvent.argtypes = [V, c.c_uint, c.c_int, L]
T.XTestFakeKeyEvent.argtypes = [V, c.c_uint, c.c_int, L]
d = X.XOpenDisplay(None); root = X.XDefaultRootWindow(d)
def walk(w):
    n = c.c_char_p(); X.XFetchName(d, w, c.byref(n))
    if n.value and n.value.endswith(b"Geotiffy"): return w
    r, p, k, m = L(), L(), c.POINTER(L)(), c.c_uint()
    X.XQueryTree(d, w, c.byref(r), c.byref(p), c.byref(k), c.byref(m))
    for i in range(m.value):
        f = walk(k[i])
        if f: return f
w = walk(root)
if not w: sys.exit("no window")
if sys.argv[1] == "size":
    X.XResizeWindow.argtypes = [V, L, c.c_uint, c.c_uint]
    X.XResizeWindow(d, w, int(sys.argv[2]), int(sys.argv[3])); X.XFlush(d)
elif sys.argv[1] in ("drag", "wheel"):
    # drag <x> <y> <dx> <dy> | wheel <x> <y> <notches, negative away>
    x, y, child = c.c_int(), c.c_int(), L()
    X.XTranslateCoordinates(d, w, root, int(sys.argv[2]), int(sys.argv[3]), c.byref(x), c.byref(y), c.byref(child))
    T.XTestFakeMotionEvent(d, -1, x.value, y.value, 0); X.XFlush(d); time.sleep(0.3)
    if sys.argv[1] == "drag":
        dx, dy = int(sys.argv[4]), int(sys.argv[5])
        T.XTestFakeButtonEvent(d, 1, 1, 0); X.XFlush(d); time.sleep(0.1)
        for i in range(1, 21):
            T.XTestFakeMotionEvent(d, -1, x.value + dx * i // 20, y.value + dy * i // 20, 0); X.XFlush(d); time.sleep(0.03)
        T.XTestFakeButtonEvent(d, 1, 0, 0); X.XFlush(d)
    else:
        n = int(sys.argv[4]); b = 4 if n > 0 else 5
        for _ in range(abs(n)):
            T.XTestFakeButtonEvent(d, b, 1, 0); T.XTestFakeButtonEvent(d, b, 0, 0); X.XFlush(d); time.sleep(0.05)
elif sys.argv[1] == "click":
    x, y, child = c.c_int(), c.c_int(), L()
    X.XTranslateCoordinates(d, w, root, int(sys.argv[2]), int(sys.argv[3]), c.byref(x), c.byref(y), c.byref(child))
    T.XTestFakeMotionEvent(d, -1, x.value, y.value, 0); X.XFlush(d); time.sleep(0.3)
    T.XTestFakeButtonEvent(d, 1, 1, 0); X.XFlush(d); time.sleep(0.1)
    T.XTestFakeButtonEvent(d, 1, 0, 0); X.XFlush(d)
else:
    code = X.XKeysymToKeycode(d, X.XStringToKeysym(sys.argv[2].encode()))
    T.XTestFakeKeyEvent(d, code, 1, 0); X.XFlush(d); time.sleep(0.1)
    T.XTestFakeKeyEvent(d, code, 0, 0); X.XFlush(d)
print("sent", sys.argv[1:])
