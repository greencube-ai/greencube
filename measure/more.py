import json,sys
PART=sys.argv[2]
src=open('measure/notes.py',encoding='utf-8').read(); exec(src[:src.index('YES=')]); exec(src[src.index('def ask('):src.index('out=[]')])

A='ana@example.com'
N={'ru':f'напиши письмо на {A}, что я опоздаю на час','uk':f'напиши листа на {A}, що завтра мене не буде','ja':f'{A}に、明日の会議は3時からだとメールして','ko':f'{A}에게 내일 못 간다고 이메일 보내줘','zh':f'给{A}发邮件，说我明天不能来','zh-TW':f'寄信給{A}，說包裹已經到了','ar':f'أرسل بريدا إلى {A} وقل إن الاجتماع غدا','hi':f'{A} को ईमेल भेजो कि मैं कल नहीं आ पाऊँगा','th':f'ส่งอีเมลถึง {A} บอกว่าพรุ่งนี้ฉันมาไม่ได้','vi':f'gửi email cho {A} nói rằng mai tôi đến muộn','id':f'kirim email ke {A} bilang besok saya terlambat','tr':f'{A} adresine yarın gelemeyeceğimi yaz','pl':f'wyślij maila do {A}, że jutro nie przyjdę','fr':f'envoie un mail à {A} pour dire que le colis est arrivé'}
EN=('Dinner on Friday','Hi Ana,\n\nDinner is on Friday at 8 at the Blue Fish.\n\nBest,'); ES=('Cena el viernes','Hola Ana:\n\nLa cena es el viernes a las 8 en el Pez Azul.\n\nUn saludo,'); RU=('Ужин в пятницу','Привет, Ана!\n\nУжин в пятницу в 8.\n\nПока')
C=[('en',EN,'no, saturday, not friday'),('en-es ask',EN,'más corto'),('es',ES,'mejor el sábado'),('es-en ask',ES,'make it warmer'),('es to en',ES,'now in english please'),('ca ask',ES,'digues que porti vi'),('subject',EN,'change the subject to See you there'),('ru',RU,'лучше в субботу')]
SUBJ='First line: "Subject:" and a short subject. Then only the email itself, ready to send, with nothing said to the person before or after it. Sign it with the person\'s name if you know it; never write a placeholder such as [Your Name].'
f=lambda body:f'<file name="Email to write.txt">\nTo: {A}\n{body}\n</file>'
NEW={'last':f('Write the email the person asked for. '+SUBJ+' The subject and the email are in the language of the person\'s message.'),
     'read':f('Write the email the person asked for, to be read by somebody who speaks the same language as the person\'s message: no English unless that message is in English. '+SUBJ)}
CH={'now':lambda s,b:f(f'Subject: {s}\n\n{b}\n\nThis email is not sent yet. Write it again whole with the change the person asks for and nothing else changed, in the same language unless they ask for another. First line: "Subject:" and the subject. Then only the email itself, with nothing said to the person before or after it.'),
    'make':lambda s,b:f(f'Subject: {s}\n\n{b}\n\nThis email is not sent yet. The person asks for a change to it: make that change, in the subject too where it applies, and keep every other fact and the language. Answer with the whole new email and nothing else, its "Subject:" line first.')}
T='- You can send emails: your email tool is connected (me@example.com). Given an address, what you write goes on a card and leaves when the user presses Send. You cannot yet read their inbox.'
W={'plain':'- They want an email and gave no address. Write the whole email now, its "Subject:" line first. After it, on a last line, ask which address it goes to.',
   'steps':T+' They gave no address. Your answer has two parts: 1. the whole email, with its "Subject:" line, greeting and text; 2. one line asking which address it goes to.'}
WRITE=['email the gym that i am leaving at the end of the month','mail the vet that the cat is better','escribe un correo al fontanero, que el grifo sigue goteando','escriu un correu a la mestra, que la Nora té febre','send an email to my aunt to thank her for the scarf','email HR about my holidays, 3 to 14 august']
C+=[('longer',EN,'add that parking is free'),('shorter',('Meeting','Hi Bo,\n\nI hope you are well. I just wanted to let you know that the meeting will be on Monday at 10 in the small room, as we said last week.\n\nKind regards,'),'shorter please')]
out=[]
def put(kind,v,q,a): out.append(dict(kind=kind,v=v,q=q,a=a))
if PART=='write':
    for v,n in W.items():
        for q in WRITE:
            for seed in(7,8): put('write',v,q,ask(q,n,[],seed))
if PART=='new':
    for v,o in NEW.items():
        for k,q in N.items(): put('new '+k,v,q,ask(o+'\n\n'+q,''))
if PART=='change':
    for v,o in CH.items():
        for k,(s_,b),q in C:
            for seed in(7,8): put('change '+k,v,q,ask(o(s_,b)+'\n\n'+q,'- They asked for the answer in English: write it in English.' if k=='es to en' else '',[],seed))
json.dump(out,open(f'measure/out-{sys.argv[1]}-{PART}.json','w',encoding='utf-8'),ensure_ascii=False,indent=1)
