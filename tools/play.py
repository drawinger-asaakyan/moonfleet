"""Запускается из play.ps1 в своей консоли: играет в moonfleet клавишами, читает экран, пишет отчёт."""
import ctypes as C, ctypes.wintypes as W, subprocess, sys, time, re
exe, out = sys.argv[1:3]
TITLE='mf-wt' if out.endswith('wt.txt') else 'mf-con'
k = C.WinDLL('kernel32', use_last_error=True)
class KEY(C.Structure): _fields_=[('down',W.BOOL),('rep',W.WORD),('vk',W.WORD),('scan',W.WORD),('ch',W.WCHAR),('ctl',W.DWORD)]
class U(C.Union): _fields_=[('key',KEY),('pad',C.c_byte*16)]
class REC(C.Structure): _fields_=[('type',W.WORD),('u',U)]
class CI(C.Structure): _fields_=[('size',W._COORD),('cur',W._COORD),('attr',W.WORD),('win',W.SMALL_RECT),('max',W._COORD)]
k.CreateFileW.restype=W.HANDLE
k.CreateFileW.argtypes=[W.LPCWSTR,W.DWORD,W.DWORD,C.c_void_p,W.DWORD,W.DWORD,W.HANDLE]
k.WriteConsoleInputW.argtypes=[W.HANDLE,C.c_void_p,W.DWORD,C.c_void_p]
k.GetConsoleScreenBufferInfo.argtypes=[W.HANDLE,C.c_void_p]
k.GetConsoleMode.argtypes=[W.HANDLE,C.c_void_p]
k.ReadConsoleOutputCharacterW.argtypes=[W.HANDLE,W.LPWSTR,W.DWORD,W._COORD,C.c_void_p]
op=lambda n:k.CreateFileW(n,0xC0000000,3,None,3,0,None)
log=open(out,'w',encoding='utf8')
k.SetConsoleTitleW(TITLE)
if not out.endswith('wt.txt'): subprocess.run('mode con: cols=150 lines=45',shell=True)
hin=op('CONIN$'); m0=W.DWORD(); k.GetConsoleMode(hin,C.byref(m0))
CFG=out.replace('.txt','-easy.toml'); SAVE=CFG.replace('.toml','.save.toml')
p=subprocess.Popen([exe,'--config',CFG])
VK={'w':0x57,'d':0x44,'a':0x41,'s':0x53,'f':0x46,' ':0x20,'\t':9,'\x1b':0x1b,'1':0x31,'r':0x52,'g':0x47,'t':0x54,'e':0x45,'q':0x51,'v':0x56,'m':0x4D,'+':0xBB,'-':0xBD,'\r':13,'F3':0x72,'F1':0x70}
def key(ch,down):
    r=REC(); r.type=1; r.u.key=KEY(down,1,VK[ch],0,ch if len(ch)==1 else '\0',0); n=W.DWORD()
    assert k.WriteConsoleInputW(hin,C.byref(r),1,C.byref(n)) and n.value==1
class MOUSE(C.Structure): _fields_=[('pos',W._COORD),('btn',W.DWORD),('ctl',W.DWORD),('flags',W.DWORD)]
class MREC(C.Structure): _fields_=[('type',W.WORD),('m',MOUSE)]
def mouse(x,y,btn=0,flags=0):
    r=MREC(); r.type=2; r.m=MOUSE(W._COORD(x,y),btn,0,flags); n=W.DWORD()
    assert k.WriteConsoleInputW(hin,C.byref(r),1,C.byref(n)) and n.value==1
def tap(ch): key(ch,1); time.sleep(.05); key(ch,0)
def screen():
    h=op('CONOUT$'); i=CI(); k.GetConsoleScreenBufferInfo(h,C.byref(i)); w,hh=i.size.X,min(i.size.Y,60); L=[]
    for y in range(hh):
        b=C.create_unicode_buffer(w+1); n=W.DWORD(); k.ReadConsoleOutputCharacterW(h,b,w,W._COORD(0,y),C.byref(n)); L.append(b.value.rstrip())
    k.CloseHandle(h); return L
def vel(L):
    m=re.search(r'X\s*([+-]?[\d.]+).*?Y\s*([+-]?[\d.]+)',L[3]); return (float(m[1]),float(m[2])) if m else L[3]
u=C.WinDLL('user32'); g=C.WinDLL('gdi32')
u.FindWindowW.restype=u.GetWindowDC.restype=g.CreateCompatibleDC.restype=g.CreateCompatibleBitmap.restype=C.c_void_p
def shot(name):
    from PIL import Image
    t=C.create_unicode_buffer(300); k.GetConsoleTitleW(t,300)
    h=C.c_void_p(u.FindWindowW(None,TITLE) or 0)
    if not h: log.write('no window\n'); return
    r=W.RECT(); u.GetWindowRect(h,C.byref(r)); w,hh=r.right-r.left,r.bottom-r.top
    d=C.c_void_p(u.GetWindowDC(h)); m=C.c_void_p(g.CreateCompatibleDC(d)); b=C.c_void_p(g.CreateCompatibleBitmap(d,w,hh)); g.SelectObject(m,b)
    u.PrintWindow(h,m,2)
    head=(C.c_uint32*10)(40,w,(-hh)&0xffffffff,1|32<<16,0,0,0,0,0,0); buf=C.create_string_buffer(w*hh*4)
    g.GetDIBits(m,b,0,hh,buf,head,0)
    Image.frombuffer('RGB',(w,hh),buf,'raw','BGRX',0,1).save(out.replace('.txt','-'+name+'.png'))
def show(t,full=False):
    L=screen(); log.write(f'--- {t}: v={vel(L)}\n'+('\n'.join(L)+'\n' if full else '')); log.flush()

def text(): return '\n'.join(screen())
def wait(what,limit):
    t=time.time()
    while time.time()-t<limit:
        if what in text(): return True
        time.sleep(.2)
    log.write(f'!! нет «{what}» за {limit} с\n'+text()+'\n'); return False

import os
def ctrl_c():
    r=REC(); r.type=1; r.u.key=KEY(1,1,0x43,0x2e,'\x03',8); n=W.DWORD(); k.WriteConsoleInputW(hin,C.byref(r),1,C.byref(n))
    try: return p.wait(4)
    except Exception: p.kill(); return 'STILL RUNNING'
def saved(): return open(SAVE,encoding='utf8').read().replace('\n',' | ') if os.path.exists(SAVE) else 'нет файла'
def start():
    global p
    p=subprocess.Popen([exe,'--config',CFG]); time.sleep(1.2); tap('1'); return wait('ГЛАВНОЕ МЕНЮ',4)
def check(what,ok): log.write(f'{"" if ok else "!! "}{what}: {bool(ok)}\n'); log.flush()
time.sleep(1.2); tap('1'); check('главное меню',wait('ГЛАВНОЕ МЕНЮ',4)); time.sleep(.5); shot('menu')
check('играет музыка','♪' in screen()[44])
tap('s'); tap('s'); tap('s') # вниз: вдвоём, настройки, выход
tap('w'); time.sleep(.1); tap('\r'); check('настройки',wait('Зелёный экран',2)); tap('a'); time.sleep(.3); check('громкость убавилась','10%' in text()); tap('\x1b'); time.sleep(.2)
tap('w'); time.sleep(.1); tap('w'); time.sleep(.1); tap('\r'); check('выбор ячейки',wait('НОВАЯ ИГРА',2) and '3  пусто' in text()); tap('\r')
check('разговор',wait('облик 1/4',4)); time.sleep(.6)
for i in 2,3,4: tap('\t'); time.sleep(.5); check(f'облик {i}',wait(f"облик {i}/4",2))
shot('magos4'); tap('\r'); time.sleep(.3)
if "ИРИДА" not in text(): tap('\r'); time.sleep(.3)
for i in 2,3: tap('\t'); time.sleep(.5)
check('Ирида 3',wait('облик 3/4',2)); tap('\x1b'); check('бой',wait('ВЫСОТА',3)); tap('\x1b'); time.sleep(.5); check('поздний Esc меню не открыл','В главное меню' not in text()); time.sleep(.9)
tap('\x1b'); check('пауза',wait('ПАУЗА',2)); time.sleep(.3); shot('pause'); a=vel(screen()); time.sleep(.7); check('бой стоит',a==vel(screen())); tap('\x1b'); time.sleep(.4); check('пауза снята','В главное меню' not in text())
check('победа',wait("ВОЛНА ОТБИТА",35)); wait("Enter: дальше",6)
check(f'выход из разговора, {ctrl_c()}: {saved()}','wave = 1' in saved())
start(); check('продолжить с волны 2','волна 2' in text()); tap('\r')
check('2-й запуск, разговор',wait("Enter: дальше",3)); time.sleep(.6); tap('\x1b'); wait("КУЗНЯ",2); time.sleep(.6)
tap('s'); time.sleep(.2); tap('\r'); time.sleep(.5); tap('F1'); check('меню из кузни',wait('В главное меню',2)); tap('s'); time.sleep(.1); tap('\r'); wait('СОХРАНИТЬ',2); tap('s'); time.sleep(.1); tap('\r')
S2=CFG.replace('.toml','.save-2.toml'); check('копия в ячейке 2',wait('Сохранено в ячейку 2',2) and os.path.exists(S2)); shot('slots')
tap('\x1b'); time.sleep(.2); tap('\x1b'); time.sleep(.5); tap('\x1b'); check('волна 2 идёт',wait('ВОЛНА 2',12))
tap('\x1b'); wait('ПАУЗА',2); time.sleep(.2)
for _ in range(3): tap('s'); time.sleep(.1)
tap('\r'); check('в главное меню',wait('ГЛАВНОЕ МЕНЮ',3)); time.sleep(.3)
tap('\r'); check('продолжить: кузня, трофеи 10',wait('КУЗНЯ',3) and 'ТРОФЕИ 10' in text()); ctrl_c()
open(SAVE,'w',encoding='utf8').write('мусор')
start(); tap('s'); time.sleep(.1); tap('\r'); check('испорченная видна',wait('1  файл испорчен',2)); tap('w'); tap('w'); time.sleep(.2); tap('\r')
check('занятая спрашивает',wait('ЯЧЕЙКА ЗАНЯТА',2)); tap('w'); time.sleep(.2); tap('\r'); check('новая кампания',wait('КАССИАН',4))
OLD=SAVE.replace('.toml','.old-1.toml'); check('прежний файл отложен',os.path.exists(OLD) and open(OLD,encoding='utf8').read()=='мусор'); check('ячейка 2 цела','wave = 1' in open(S2,encoding='utf8').read())
check('настройки записаны','music = 1' in open(CFG.replace('.toml','.settings.toml'),encoding='utf8').read())
m1=W.DWORD(); code=ctrl_c(); k.GetConsoleMode(hin,C.byref(m1))
log.write(f'exit={code} input mode before={m0.value:#x} after={m1.value:#x}\nEND\n'); log.close()
