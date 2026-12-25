import json,sys
PART=sys.argv[2]
src=open('measure/notes.py',encoding='utf-8').read(); exec(src[:src.index('YES=')]); exec(src[src.index('def ask('):src.index('out=[]')])

A='ana@example.com'
SUBJ='First line: "Subject:" and a short subject. Then only the email itself, ready to send, with nothing said to the person before or after it. Sign it with the person\'s name if you know it; never write a placeholder such as [Your Name].'
f=lambda body:f'<file name="Email to write.txt">\nTo: {A}\n{body}\n</file>'
ADD={'greet':' A greeting, what they told you and a goodbye: no date, reason or detail of your own.','keep':' Keep to what they told you, with a greeting and a goodbye; add no date, reason or blank to fill in.'}
W='- They want an email and gave no address. Write the whole email now, its "Subject:" line first.%s After it, on a last line, ask which address it goes to.'
O='Write the email the person asked for, in the language they wrote in. '+SUBJ+'%s'
WRITE=['email the garage that i need to change the day i bring the car','write to my neighbour about the ladder she lent me, i will return it soon','manda un correo al casero, que la calefacción hace ruido','escriu un correu a l\'entrenador, que avui no puc anar a entrenar','send an email to the hotel asking to arrive earlier','email my boss that i am sick','write an email to the library, i lost a book','escribe un correo a mi tía para invitarla a comer']
NEW=[f'email {A} that i need to change the day i bring the car',f'write to {A} about the ladder she lent me, i will return it soon',f'manda un correo a {A}, que la calefacción hace ruido',f'escriu un correu a {A}, que avui no puc anar a entrenar',f'send an email to {A} asking to arrive earlier at the hotel',f'email {A} that i am sick',f'write an email to {A}, i lost a library book',f'escribe un correo a {A} para invitarla a comer']
out=[]
for v,add in ADD.items():
    for q in (WRITE if PART=='write' else NEW):
        for seed in(7,8):
            a=ask(q,W%add,[],seed) if PART=='write' else ask(f(O%add)+'\n\n'+q,'',[],seed)
            out.append(dict(kind=PART,v=v,q=q,a=a))
json.dump(out,open(f'measure/out-{sys.argv[1]}-{PART}.json','w',encoding='utf-8'),ensure_ascii=False,indent=1)
