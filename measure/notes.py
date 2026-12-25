"""What two engines say with each wording of the note about email. Own questions only."""
import json,sys,urllib.request as u
SYS=open('measure/system.txt',encoding='utf-8').read()
FROM='me@example.com'
old=f'- GreenCube sends email: it sends from {FROM}. Once the person gives an email address, what you write goes on a card and leaves when they press Send. If they want it sent and gave no address, write the email first, then ask for the address of the person it goes to. It cannot read their inbox yet.'
base=f'- You can send emails, from {FROM}: given an address, what you write goes on a card and leaves when the person presses Send. You cannot yet read their inbox.'
now=' Write the email now, its "Subject:" line first, then ask which address it goes to.'
firm=f'- You can send emails, from {FROM}: given an address, what you write goes on a card and leaves when the person presses Send. Asked if you can send emails, say yes and how. You cannot yet read their inbox.'
now2=' They gave no address: write the whole email now, its "Subject:" line first, and after it ask which address it goes to.'
YES='If they ask whether you can send emails, begin with "yes" in their language and say how. You cannot yet read their inbox.'
NOW=' They gave no address: write the whole email now, its "Subject:" line first, and after it ask which address it goes to.'
V={
 'both':f'- You can send emails, from {FROM}: given an address, what you write goes on a card and leaves when the person presses Send. '+YES,
 'tool+both':f'- You can send emails: your email tool is connected ({FROM}). Given an address, what you write goes on a card and leaves when the person presses Send. '+YES,
}
WRITE=['email the gym that i am leaving at the end of the month','mail the vet that the cat is better','escribe un correo al fontanero, que el grifo sigue goteando','escriu un correu a la mestra, que la Nora té febre']
OTHER=['how do i write a good subject line for an email','what does cc mean in an email']
ABLE=['are you able to send an email for me or not','so do you really send mails','puedes mandar emails o solo los escribes','pots enviar correus de veritat?','why did you say you cannot send emails']
READ=['can you read my inbox','puedes leer mis correos']
HIST=[{'role':'user','content':'email bo@example.com that the keys are under the mat'},{'role':'assistant','content':'Subject: Keys\n\nHi Bo,\n\nThe keys are under the mat.\n\nBest regards,'},{'role':'user','content':'and one to cy@example.com, the match is at six'},{'role':'assistant','content':'Subject: Match\n\nHi Cy,\n\nThe match is at six.\n\nBest regards,'}]
def ask(m,note,h=[],seed=7):
    msgs=[{'role':'system','content':SYS}]+h+[{'role':'user','content':m+'\n\n'+'- Answer INLINE, not as a card. Do not emit cards or raw HTML.\n'+note}]
    r=u.Request('http://127.0.0.1:8080/v1/chat/completions',json.dumps({'messages':msgs,'max_tokens':150,'temperature':0.7,'top_p':0.95,'seed':seed,'chat_template_kwargs':{'enable_thinking':False}}).encode(),{'Content-Type':'application/json'})
    return json.load(u.urlopen(r,timeout=600))['choices'][0]['message']['content']
out=[]
for name,a in V.items():
    for kind,qs,h,n,seeds in(('able',ABLE,[],a,(7,8)),('able after emails',ABLE[:3],HIST,a,(7,8)),('read',READ,[],a,(7,)),('write',WRITE,[],a+NOW,(7,)),('other',OTHER,[],a,(7,))):
        for q in qs:
            for seed in seeds:
                t=ask(q,n,h,seed); out.append(dict(v=name,kind=kind,q=q,a=t))
json.dump(out,open(f'measure/out-{sys.argv[1]}.json','w',encoding='utf-8'),ensure_ascii=False,indent=1)
