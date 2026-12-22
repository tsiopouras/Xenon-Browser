# fair.py <real path of the program>: every process running that file, by /proc/<pid>/exe
import os,sys
t=n=0
for p in os.listdir('/proc'):
    if p.isdigit():
        try:
            if os.readlink(f'/proc/{p}/exe')!=sys.argv[1]: continue
            t+=[int(l.split()[1]) for l in open(f'/proc/{p}/smaps_rollup') if l.startswith('Pss:')][0]; n+=1
        except OSError: pass
print(f'{n} processes, {t/1024:.0f} MB')
