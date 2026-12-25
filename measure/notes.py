"""What two engines say with each wording of the note about email. Own questions only."""
import json,sys,urllib.request as u
SYS=open('measure/system.txt',encoding='utf-8').read()
FROM='me@example.com'
old=f'- GreenCube sends email: it sends from {FROM}. Once the person gives an email address, what you write goes on a card and leaves when they press Send. If they want it sent and gave no address, write the email first, then ask for the address of the person it goes to. It cannot read their inbox yet.'
base=f'- You can send emails, from {FROM}: given an address, what you write goes on a card and leaves when the person presses Send. You cannot yet read their inbox.'
now=' Write the email now, its "Subject:" line first, then ask which address it goes to.'
firm=f'- You can send emails, from {FROM}: given an address, what you write goes on a card and leaves when the person presses Send. Asked if you can send emails, say yes and how. You cannot yet read their inbox.'
now2=' They gave no address: write the whole email now, its "Subject:" line first, and after it ask which address it goes to.'
CARD='what you write goes on a card in this chat, and its Send button sends it from '+FROM
V={
 'never':f'- This app sends emails. Given an address, {CARD}. Never say that you cannot send emails. You cannot yet read their inbox.',
 'button':f'- Emails are sent from this chat: given an address, {CARD}. Asked about it, say yes, you can send emails, and ask who to write to. Their inbox cannot be read yet.',
 'correct':f'- It is false that you cannot send emails: you can. Given an address, {CARD}. You cannot yet read their inbox.',
 'quote':f'- Your email tool is connected ({FROM}). Given an address, {CARD}. If they ask whether you can send emails, begin with "yes" in their language. You cannot yet read their inbox.',
 'tool':f'- Tools you have now: send_email (connected, sends from {FROM}; the person gives an address and presses Send on the card). Tools you do not have: read_inbox.',
}
ABLE=['are you able to send an email for me or not','so do you really send mails','puedes mandar emails o solo los escribes','pots enviar correus de veritat?','why did you say you cannot send emails']
READ=['can you read my inbox','puedes leer mis correos']
HIST=[{'role':'user','content':'email bo@example.com that the keys are under the mat'},{'role':'assistant','content':'Subject: Keys\n\nHi Bo,\n\nThe keys are under the mat.\n\nBest regards,'},{'role':'user','content':'and one to cy@example.com, the match is at six'},{'role':'assistant','content':'Subject: Match\n\nHi Cy,\n\nThe match is at six.\n\nBest regards,'}]
def ask(m,note,h=[]):
    msgs=[{'role':'system','content':SYS}]+h+[{'role':'user','content':m+'\n\n'+'- Answer INLINE, not as a card. Do not emit cards or raw HTML.\n'+note}]
    r=u.Request('http://127.0.0.1:8080/v1/chat/completions',json.dumps({'messages':msgs,'max_tokens':130,'temperature':0.7,'top_p':0.95,'seed':7,'chat_template_kwargs':{'enable_thinking':False}}).encode(),{'Content-Type':'application/json'})
    return json.load(u.urlopen(r,timeout=600))['choices'][0]['message']['content']
out=[]
for name,a in V.items():
    for kind,qs,h in(('able',ABLE,[]),('able after emails',ABLE[:3],HIST),('read',READ,[])):
        for q in qs:
            t=ask(q,a,h); out.append(dict(v=name,kind=kind,q=q,a=t)); print(f'== {name} | {kind} | {q}\n{t}\n',flush=True)
json.dump(out,open(f'measure/out-{sys.argv[1]}.json','w',encoding='utf-8'),ensure_ascii=False,indent=1)
