"""What two engines say with each wording of the note about email. Own questions only."""
import json,sys,urllib.request as u
SYS=open('measure/system.txt',encoding='utf-8').read()
FROM='me@example.com'
old=f'- GreenCube sends email: it sends from {FROM}. Once the person gives an email address, what you write goes on a card and leaves when they press Send. If they want it sent and gave no address, write the email first, then ask for the address of the person it goes to. It cannot read their inbox yet.'
base=f'- You can send emails, from {FROM}: given an address, what you write goes on a card and leaves when the person presses Send. You cannot yet read their inbox.'
now=' Write the email now, its "Subject:" line first, then ask which address it goes to.'
firm=f'- You can send emails, from {FROM}: given an address, what you write goes on a card and leaves when the person presses Send. Asked if you can send emails, say yes and how. You cannot yet read their inbox.'
now2=' They gave no address: write the whole email now, its "Subject:" line first, and after it ask which address it goes to.'
V={'old':(old,old),'new':(base,base+now),'firm':(firm,base+now2)}
ABLE=['are you able to send an email for me or not','so do you really send mails','puedes mandar emails o solo los escribes','pots enviar correus de veritat?','tu peux envoyer un mail pour moi ?','why did you say you cannot send emails']
READ=['can you read my inbox','puedes leer mis correos']
WRITE=['email the gym that i am leaving at the end of the month','mail the vet that the cat is better','escribe un correo al fontanero, que el grifo sigue goteando','escriu un correu a la mestra, que la Nora té febre','send an email to my aunt to thank her for the scarf','email HR about my holidays, 3 to 14 august']
HIST=[{'role':'user','content':'email bo@example.com that the keys are under the mat'},{'role':'assistant','content':'Subject: Keys\n\nHi Bo,\n\nThe keys are under the mat.\n\nBest regards,'},{'role':'user','content':'and one to cy@example.com, the match is at six'},{'role':'assistant','content':'Subject: Match\n\nHi Cy,\n\nThe match is at six.\n\nBest regards,'}]
def ask(m,note,h=[]):
    msgs=[{'role':'system','content':SYS}]+h+[{'role':'user','content':m+'\n\n'+'- Answer INLINE, not as a card. Do not emit cards or raw HTML.\n'+note}]
    r=u.Request('http://127.0.0.1:8080/v1/chat/completions',json.dumps({'messages':msgs,'max_tokens':260,'temperature':0.7,'top_p':0.95,'seed':7,'chat_template_kwargs':{'enable_thinking':False}}).encode(),{'Content-Type':'application/json'})
    return json.load(u.urlopen(r,timeout=600))['choices'][0]['message']['content']
out=[]
for name,(a,w) in V.items():
    for kind,qs,note,h in(('able',ABLE,a,[]),('able after emails',ABLE[:3],a,HIST),('read',READ,a,[]),('write',WRITE,w,[])):
        for q in qs:
            t=ask(q,note,h); out.append(dict(v=name,kind=kind,q=q,a=t)); print(f'== {name} | {kind} | {q}\n{t}\n',flush=True)
json.dump(out,open(f'measure/out-{sys.argv[1]}.json','w',encoding='utf-8'),ensure_ascii=False,indent=1)
