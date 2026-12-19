import os,sys
pat=sys.argv[1]; tot=0; n=0
for p in os.listdir('/proc'):
    if not p.isdigit(): continue
    try:
        cmd=open(f'/proc/{p}/cmdline','rb').read().replace(b'\0',b' ').decode()
        if pat in cmd and 'pss.py' not in cmd:
            for l in open(f'/proc/{p}/smaps_rollup'):
                if l.startswith('Pss:'): tot+=int(l.split()[1]); n+=1
    except Exception: pass
print(f"{n} processes, {tot/1024:.0f} MB PSS")
