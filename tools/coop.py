"""Запускается из coop.ps1 в своей консоли: один из двух игроков кооператива. Играет клавишами, читает экран.
Аргументы: игра, отчёт, роль host или guest, порт, плохая связь или '-'."""
import ctypes as C, ctypes.wintypes as W, os, subprocess, sys, time, re
exe, out, role, port, bad = sys.argv[1:6]
TITLE=os.path.basename(out)[:-4]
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
k.SetConsoleTitleW(TITLE); subprocess.run('mode con: cols=150 lines=45',shell=True)
hin=op('CONIN$')
CFG=out.replace('.txt','.toml'); SAVE=CFG.replace('.toml','.coop.save.toml'); HOST=role=='host'
MENUNET=port=='menunet' # то же, но через интернет по кодам
MENU=port=='menu' or MENUNET # игру создают и находят в главном меню
NET=port=='internet' # по кодам, через настоящие серверы STUN
args=[exe,'--config',CFG]+(['--port','7794' if MENUNET else '7793'] if MENU else ['--host' if HOST else '--join','--internet'] if NET else ['--host','--port',port] if HOST else ['--join','127.0.0.1:'+port])+([] if bad=='-' else ['--net-test',bad])
p=subprocess.Popen(args)
VK={'w':0x57,'d':0x44,'a':0x41,'s':0x53,'f':0x46,' ':0x20,'\t':9,'\x1b':0x1b,'1':0x31,'r':0x52,'g':0x47,'t':0x54,'e':0x45,'q':0x51,'v':0x56,'m':0x4D,'+':0xBB,'-':0xBD,'\r':13,'\b':8,'F3':0x72,'p':0x50,'.':0xBE,':':0xBA}
def key(ch,down):
    r=REC(); r.type=1; r.u.key=KEY(down,1,VK.get(ch,ord(ch[0])),0,ch if len(ch)==1 else '\0',0); n=W.DWORD()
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
def text(): return '\n'.join(screen())
def wait(what,limit):
    t=time.time()
    while time.time()-t<limit:
        if what in text(): return True
        time.sleep(.2)
    log.write(f'!! нет «{what}» за {limit} с\n'+text()+'\n'); return False

def ctrl_c():
    r=REC(); r.type=1; r.u.key=KEY(1,1,0x43,0x2e,'\x03',8); n=W.DWORD(); k.WriteConsoleInputW(hin,C.byref(r),1,C.byref(n))
    try: return p.wait(4)
    except Exception: p.kill(); return 'STILL RUNNING'

t0=time.time()
def say(what,value): log.write(f'{time.time()-t0:5.1f} {what}: {value}\n'); log.flush()
def gone(what,limit):
    t=time.time()
    while time.time()-t<limit:
        if what not in text(): return True
        time.sleep(.2)
    log.write(f'!! не пропало «{what}» за {limit} с\n'+text()+'\n'); return False
def talk_over():
    t=time.time()
    while 'Enter: дальше' in text() and time.time()-t<12: tap('\x1b'); time.sleep(.6)
cut='cut=' in bad
if NET:
    CODE=re.compile(r'\b[0-9A-HJKMNP-TV-Z]{24}\b'); t=time.time()
    while not CODE.search(text()) and time.time()-t<10: time.sleep(.1)
    mine=CODE.search(text())[0]; say('свой код за','%.1f с'%(time.time()-t))
    open(out+'.code','w').write(mine); other=out.replace('host','guest') if HOST else out.replace('guest','host')
    while not (os.path.exists(other+'.code') and len(open(other+'.code').read())==24): time.sleep(.1)
    if not HOST: time.sleep(4) # создатель успел войти раньше
    for ch in mine[:-1]+'\r': tap(ch)
    say('опечатку заметил', wait('Это не код',3))
    for ch in open(other+'.code').read()+'\r': tap(ch)
if MENU:
    time.sleep(1.2); tap('1'); say('главное меню', wait('ГЛАВНОЕ МЕНЮ',4)); time.sleep(.2); tap('s'); time.sleep(.1); tap('\r'); wait('ИГРАТЬ ВДВОЁМ',2); time.sleep(.1)
    if MENUNET:
        for _ in range(2 if HOST else 3): tap('s'); time.sleep(.1)
        tap('\r'); CODE=re.compile(r'\b[0-9A-HJKMNP-TV-Z]{24}\b'); t=time.time()
        while not CODE.search(text()) and time.time()-t<10: time.sleep(.1)
        mine=CODE.search(text())[0]; open(out+'.code','w').write(mine); other=out.replace('host','guest') if HOST else out.replace('guest','host')
        while not (os.path.exists(other+'.code') and len(open(other+'.code').read())==24): time.sleep(.1)
        for ch in mine+'\r': tap(ch)
        say('свой код не принял', wait('Это ваш код',3)); shot('code')
        for _ in mine: tap('\b')
        for ch in open(other+'.code').read()+('\r' if HOST else ''): tap(ch)
        if not HOST: time.sleep(3); tap('\r') # создатель успел войти раньше
    elif HOST: tap('\r')
    else:
        tap('s'); time.sleep(.1); tap('\r'); wait('Адрес:',2); tap('x'); time.sleep(.1); tap('\r'); say('плохой адрес замечен', wait('не понимаю адрес',9)); tap('\b')
        for ch in '127.0.0.1:7793\r': tap(ch)
if HOST: say('ждёт напарника', wait('ЖДЁМ НАПАРНИКА',5)); shot('lobby')
say('разговор начался', wait('напарник',15) and gone('ЖДЁМ НАПАРНИКА',15) and gone('ПОДКЛЮЧАЕМСЯ',15)); time.sleep(1); shot('talk'); talk_over()
say('бой', wait('ВЫСОТА',10))
def x(): m=re.search(r'X\s*([+-]?[\d.]+)',screen()[3]); return float(m[1]) if m else None
if not HOST:
    key('d',1); time.sleep(.3); a=x(); time.sleep(.9); b=x(); key('d',0); say('разгон вправо',f'{a} затем {b}, слушается {b is not None and b>3}')
    key('a',1); time.sleep(1.2); key('a',0)
else: time.sleep(1.5)
say('напарник виден', 'НАПАРНИК' in text()); shot('sky'); P=[]
for _ in range(8): P+=re.findall(r'(\d+) мс',text()); time.sleep(.25)
say('задержка, мс', ' '.join(P))
if cut:
    say('обрыв замечен', wait('СВЯЗЬ',25)); shot('lost'); say('связь вернулась', gone('СВЯЗЬ',15))
key('e',1)
def won():
    # Волну могли добить раньше, чем мы сюда дошли: тогда на экране уже второй разговор.
    t=time.time()
    while time.time()-t<45:
        now=text()
        if 'ВОЛНА ОТБИТА' in now or 'Enter: дальше' in now: return True
        time.sleep(.2)
    log.write('!! волна не отбита за 45 с\n'+text()+'\n'); return False
say('победа', won()); key('e',0); say('второй разговор', wait('Enter: дальше',10)); time.sleep(.6); talk_over()
say('кузня', wait('КУЗНЯ',8)); time.sleep(.8)
if not HOST: tap('s'); time.sleep(.2); tap('\r'); time.sleep(.8); say('купил щит, трофеев', re.findall(r'ТРОФЕИ \d+',text())); tap('\t'); time.sleep(.8)
else: time.sleep(2); say('кошелёк создателя', re.findall(r'ТРОФЕИ \d+',text()))
shot('forge'); tap('\x1b'); time.sleep(.5)
say('снова бой', wait('ВЫСОТА',10))
if MENU: time.sleep(1.2) # сразу после кузни Esc меню не открывает
if HOST: tap('\x1b' if MENU else 'p')
say('пауза у обоих', wait('В главное меню' if MENU and HOST else 'МОЛИТВЕННАЯ',5)); time.sleep(1)
if HOST and MENU: shot('pause'); tap('\x1b')
if not HOST and not MENU: tap('p')
say('пауза снята', gone('МОЛИТВЕННАЯ',8)); say('волна 2', wait('ВОЛНА 2',12)); time.sleep(1.5); shot('wave2')
if HOST and MENU:
    tap('\x1b'); wait('В главное меню',3); time.sleep(.2)
    for _ in range(2): tap('s'); time.sleep(.1)
    tap('\r'); say('ушёл в главное меню', wait('ГЛАВНОЕ МЕНЮ',3)); time.sleep(3); say('выход',ctrl_c())
elif HOST: say('выход',ctrl_c())
else:
    say('создатель ушёл', wait('НАПАРНИК ЗАКРЫЛ',15)); shot('left'); tap('\r'); say('ведёт сам', gone('НАПАРНИК ЗАКРЫЛ',5)); time.sleep(1); say('дальше', 'КУЗНЯ' in text()); shot('alone'); say('выход',ctrl_c())
say('сохранение', open(SAVE,encoding='utf8').read().replace('\n',' | ') if os.path.exists(SAVE) else '!! нет')
say('одиночное сохранение не тронуто', not os.path.exists(CFG.replace('.toml','.save.toml')))
log.write('END\n'); log.close()
