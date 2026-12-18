//! Small tools the app makes itself: a calculator has one right shape, so no engine
//! writes it. E2B took 124 s over a calculator with its 1 key among the operators, and
//! 5 of 8 tools asked for came back as text or code on every engine (robot, 2026-11-02).
//! Asked for by name in the chat, these open at once and work on any engine. A tool
//! with a job of its own ("mortgage calculator") stays with the engine.

const STYLE: &str = r#"*{box-sizing:border-box}
html,body{margin:0;min-height:100%}
body{font-family:system-ui,"Segoe UI",sans-serif;background:#f3f1ea;color:#23211c;display:flex;justify-content:center;padding:24px 16px}
main{width:100%;max-width:420px;background:#fffdf8;border:1px solid #ddd8c9;border-radius:18px;padding:22px;box-shadow:0 8px 28px rgba(50,45,30,.1)}
h1{font-size:1.25rem;margin:0 0 16px}
label{display:block;font-size:.85rem;color:#5d594d;margin:12px 0 4px}
input,select{width:100%;font:inherit;padding:10px 12px;border:1px solid #cfc9b8;border-radius:10px;background:#fff;color:inherit}
button{font:inherit;border:0;border-radius:10px;padding:12px;background:#e9e5d8;color:inherit;cursor:pointer}
button:hover{filter:brightness(.96)}
button.go{background:#5d7a3e;color:#fff;font-weight:600}
.row{display:flex;gap:8px;margin-top:12px}.row>*{flex:1;min-width:0}
.big{font-size:2.6rem;font-weight:700;text-align:center;font-variant-numeric:tabular-nums;margin:14px 0;overflow-wrap:anywhere}
.out{margin-top:14px;padding:14px;background:#f1eee2;border-radius:10px;font-size:1.15rem;font-weight:600;overflow-wrap:anywhere}
.note{font-size:.8rem;color:#6d695c;margin-top:10px}
ul{list-style:none;padding:0;margin:14px 0 0}
li{display:flex;align-items:center;gap:8px;padding:8px 0;border-bottom:1px solid #ece8da}
li span{flex:1;min-width:0;overflow-wrap:anywhere}li.done span{text-decoration:line-through;color:#8a8677}
li input{width:auto}li button{padding:6px 10px}
@media (prefers-color-scheme:dark){body{background:#1d1c18;color:#ece8da}main{background:#282620;border-color:#3d3a30}input,select{background:#1f1e19;border-color:#4a463a}button{background:#3a372d}.out{background:#33302a}label,.note{color:#b4af9e}li{border-color:#3d3a30}}"#;

const CALCULATOR: &str = r#"<main><h1>{{title}}</h1>
<div class="out" id="screen" style="text-align:right;min-height:3.2rem;font-size:1.6rem">0</div>
<div id="keys" style="display:grid;grid-template-columns:repeat(4,1fr);gap:8px;margin-top:12px"></div></main>
<script>
const keys=["C","⌫","%","÷","7","8","9","×","4","5","6","−","1","2","3","+","0",".","(",")"];
let text="";let shown=false;const screen=document.getElementById("screen");
function value(){let at=0;const s=text;
 function num(){const start=at;while(at<s.length&&/[0-9.]/.test(s[at]))at++;if(start===at)throw 0;const n=parseFloat(s.slice(start,at));if(isNaN(n))throw 0;return n}
 function atom(){if(s[at]==="−"){at++;return -atom()}if(s[at]==="("){at++;const v=sum();if(s[at]!==")")throw 0;at++;return post(v)}return post(num())}
 function post(v){while(s[at]==="%"){at++;v=v/100}return v}
 function product(){let v=atom();while(s[at]==="×"||s[at]==="÷"){const o=s[at++];const r=atom();if(o==="÷"&&r===0)throw 1;v=o==="×"?v*r:v/r}return v}
 function sum(){let v=product();while(s[at]==="+"||s[at]==="−"){const o=s[at++];const r=product();v=o==="+"?v+r:v-r}return v}
 const v=sum();if(at!==s.length)throw 0;return v}
function press(k){
 if(k==="C"){text="";shown=false}
 else if(k==="⌫"){text=shown?"":text.slice(0,-1);shown=false}
 else if(k==="="){try{const v=value();text=String(parseFloat(v.toPrecision(12))).replace("-","−");shown=true}catch(e){screen.textContent=e===1?"{{cannot_divide}}":"{{check}}";return}}
 else{if(shown&&/[0-9.(]/.test(k))text="";shown=false;text+=k}
 screen.textContent=text||"0"}
keys.concat(["="]).forEach(k=>{const b=document.createElement("button");b.textContent=k;if(k==="=")b.className="go",b.style.gridColumn="span 4";b.onclick=()=>press(k);document.getElementById("keys").append(b)});
addEventListener("keydown",e=>{const m={"*":"×","/":"÷","-":"−","Enter":"=","Backspace":"⌫","Escape":"C"};const k=m[e.key]||e.key;if(keys.includes(k)||k==="="){e.preventDefault();press(k)}});
</script>"#;

const UNITS: &str = r#"<main><h1>{{title}}</h1>
<label for="kind">{{what}}</label><select id="kind"></select>
<label for="amount">{{amount}}</label><input id="amount" type="number" value="1" step="any">
<div class="row"><div><label for="from">{{from}}</label><select id="from"></select></div><div><label for="to">{{to}}</label><select id="to"></select></div></div>
<div class="row"><button id="swap">⇄ {{swap}}</button></div>
<div class="out" id="out"></div></main>
<script>
const T={ {{length}}:{km:1000,m:1,cm:.01,mm:.001,mi:1609.344,yd:.9144,ft:.3048,in:.0254},{{weight}}:{t:1000,kg:1,g:.001,mg:.000001,lb:.45359237,oz:.028349523125},{{volume}}:{L:1,mL:.001,"gal (US)":3.785411784,"pt (US)":.473176473,"fl oz (US)":.0295735295625},{{speed}}:{"km/h":1/3.6,"m/s":1,mph:.44704,kn:.514444},{{temperature}}:{"°C":0,"°F":0,K:0} };
const $=i=>document.getElementById(i);
function fill(){const k=$("kind").value;const u=Object.keys(T[k]);for(const s of[$("from"),$("to")]){s.innerHTML="";u.forEach(n=>s.add(new Option(n,n)))}$("to").selectedIndex=1;go()}
function toC(v,u){return u==="°F"?(v-32)*5/9:u==="K"?v-273.15:v}function fromC(v,u){return u==="°F"?v*9/5+32:u==="K"?v+273.15:v}
function go(){const k=$("kind").value,a=parseFloat($("amount").value),f=$("from").value,t=$("to").value;if(isNaN(a)){$("out").textContent="{{enter_number}}";return}
 const r=T[k][f]===0&&T[k][t]===0?fromC(toC(a,f),t):a*T[k][f]/T[k][t];$("out").textContent=a+" "+f+" = "+parseFloat(r.toPrecision(10))+" "+t}
Object.keys(T).forEach(n=>$("kind").add(new Option(n,n)));$("kind").onchange=fill;["amount","from","to"].forEach(i=>$(i).oninput=go);
$("swap").onclick=()=>{const f=$("from").value;$("from").value=$("to").value;$("to").value=f;go()};
fill();
</script>"#;

const CURRENCY: &str = r#"<main><h1>{{title}}</h1>
<label for="amount">{{amount}}</label><input id="amount" type="number" value="100" step="any">
<div class="row"><div><label for="from">{{from}}</label><input id="from" value="EUR"></div><div><label for="to">{{to}}</label><input id="to" value="USD"></div></div>
<label for="rate">{{rate_label}}</label><input id="rate" type="number" step="any" placeholder="{{rate_hint}}">
<div class="out" id="out"></div><p class="note">{{rate_note}}</p></main>
<script>
const $=i=>document.getElementById(i);
function go(){const a=parseFloat($("amount").value),r=parseFloat($("rate").value);$("out").textContent=isNaN(a)||isNaN(r)?"{{enter_rate}}":a+" "+$("from").value+" = "+(a*r).toFixed(2)+" "+$("to").value}
["amount","from","to","rate"].forEach(i=>$(i).oninput=go);go();
</script>"#;

const COUNTDOWN: &str = r#"<main><h1>{{title}}</h1>
<label for="when">{{when}}</label><input id="when" type="datetime-local">
<div class="big" id="left">—</div><div class="row" style="text-align:center;font-size:.85rem"><span>{{days}}</span><span>{{hours}}</span><span>{{minutes}}</span><span>{{seconds}}</span></div></main>
<script>
const when=document.getElementById("when"),left=document.getElementById("left");
try{const s=localStorage.getItem("gc-when");if(s)when.value=s}catch(e){}
if(!when.value){const d=new Date(Date.now()+7*864e5);d.setMinutes(d.getMinutes()-d.getTimezoneOffset());when.value=d.toISOString().slice(0,16)}
const two=n=>String(n).padStart(2,"0");
function tick(){const ms=new Date(when.value)-Date.now();if(isNaN(ms)){left.textContent="—";return}if(ms<=0){left.textContent="{{reached}}";return}
 const s=Math.floor(ms/1000);left.textContent=Math.floor(s/86400)+" : "+two(Math.floor(s/3600)%24)+" : "+two(Math.floor(s/60)%60)+" : "+two(s%60)}
when.oninput=()=>{try{localStorage.setItem("gc-when",when.value)}catch(e){}tick()};setInterval(tick,1000);tick();
</script>"#;

const TIMER: &str = r#"<main><h1>{{title}}</h1>
<div class="row"><div><label for="min">{{minutes}}</label><input id="min" type="number" min="0" value="{{start_minutes}}"></div><div><label for="sec">{{seconds}}</label><input id="sec" type="number" min="0" max="59" value="0"></div></div>
<div class="big" id="left">00:00</div>
<div class="row"><button class="go" id="start">{{start}}</button><button id="reset">{{reset}}</button></div></main>
<script>
const $=i=>document.getElementById(i);let left=0,end=0,run=null;const two=n=>String(n).padStart(2,"0");
function set(){left=Math.max(0,(parseInt($("min").value)||0)*60+(parseInt($("sec").value)||0));show()}
function show(){$("left").textContent=two(Math.floor(left/60))+":"+two(left%60)}
function beep(){try{const a=new AudioContext();[0,.4,.8].forEach(t=>{const o=a.createOscillator();o.connect(a.destination);o.start(a.currentTime+t);o.stop(a.currentTime+t+.25)})}catch(e){}}
function stop(){clearInterval(run);run=null;$("start").textContent="{{start}}"}
$("start").onclick=()=>{if(run){stop();return}if(left<=0)set();if(left<=0)return;end=Date.now()+left*1000;$("start").textContent="{{pause}}";run=setInterval(()=>{left=Math.max(0,Math.ceil((end-Date.now())/1000));show();if(left<=0){stop();$("left").textContent="{{done}}";beep()}},200)};
$("reset").onclick=()=>{stop();set()};$("min").oninput=$("sec").oninput=()=>{if(!run)set()};set();
</script>"#;

const POMODORO: &str = r#"<main><h1>{{title}}</h1>
<div class="row"><button class="go" id="focus">{{focus}} ({{focus_minutes}}m)</button><button id="brk">{{break_label}} ({{break_minutes}}m)</button></div>
<div class="big" id="left">25:00</div>
<div class="row"><button class="go" id="start">{{start}}</button><button id="reset">{{reset}}</button></div></main>
<script>
const $=i=>document.getElementById(i);const FOCUS={{focus_minutes}}*60,BREAK={{break_minutes}}*60;let mode="focus",left=FOCUS,end=0,run=null;const two=n=>String(n).padStart(2,"0");
function show(){$("left").textContent=two(Math.floor(left/60))+":"+two(left%60)}
function beep(){try{const a=new AudioContext();[0,.4,.8].forEach(t=>{const o=a.createOscillator();o.connect(a.destination);o.start(a.currentTime+t);o.stop(a.currentTime+t+.25)})}catch(e){}}
function stop(){clearInterval(run);run=null;$("start").textContent="{{start}}"}
function pick(m){stop();mode=m;left=m==="focus"?FOCUS:BREAK;$("focus").className=m==="focus"?"go":"";$("brk").className=m==="break"?"go":"";show()}
$("focus").onclick=()=>pick("focus");$("brk").onclick=()=>pick("break");
$("start").onclick=()=>{if(run){stop();return}if(left<=0)left=mode==="focus"?FOCUS:BREAK;end=Date.now()+left*1000;$("start").textContent="{{pause}}";run=setInterval(()=>{left=Math.max(0,Math.ceil((end-Date.now())/1000));show();if(left<=0){stop();$("left").textContent="{{done}}";beep()}},200)};
$("reset").onclick=()=>pick(mode);pick("focus");
</script>"#;

const STOPWATCH: &str = r#"<main><h1>{{title}}</h1><div class="big" id="time">00:00.00</div>
<div class="row"><button class="go" id="start">{{start}}</button><button id="lap">{{lap}}</button><button id="reset">{{reset}}</button></div><ul id="laps"></ul></main>
<script>
const $=i=>document.getElementById(i);let total=0,from=0,run=null;const two=n=>String(n).padStart(2,"0");
const now=()=>total+(run?Date.now()-from:0);
function text(ms){const c=Math.floor(ms/10);const h=Math.floor(c/360000);return(h?h+":":"")+two(Math.floor(c/6000)%60)+":"+two(Math.floor(c/100)%60)+"."+two(c%100)}
function show(){$("time").textContent=text(now())}
$("start").onclick=()=>{if(run){total=now();clearInterval(run);run=null;$("start").textContent="{{start}}"}else{from=Date.now();run=setInterval(show,40);$("start").textContent="{{pause}}"}};
$("lap").onclick=()=>{if(now()===0)return;const li=document.createElement("li");const s=document.createElement("span");s.textContent="{{lap}} "+($("laps").children.length+1)+": "+text(now());li.append(s);$("laps").prepend(li)};
$("reset").onclick=()=>{clearInterval(run);run=null;total=0;$("start").textContent="{{start}}";$("laps").innerHTML="";show()};
</script>"#;

const TODO: &str = r#"<main><h1>{{title}}</h1><div class="row"><input id="new" placeholder="{{add_hint}}" aria-label="{{add_hint}}"><button class="go" id="add" style="flex:0 0 auto">{{add}}</button></div>
<ul id="list"></ul><p class="note" id="count"></p></main>
<script>
const $=i=>document.getElementById(i);let items=[];
try{items=JSON.parse(localStorage.getItem("gc-todo")||"[]")}catch(e){}
function save(){try{localStorage.setItem("gc-todo",JSON.stringify(items))}catch(e){}}
function draw(){const l=$("list");l.innerHTML="";items.forEach((it,i)=>{const li=document.createElement("li");if(it.done)li.className="done";const c=document.createElement("input");c.type="checkbox";c.checked=it.done;c.onchange=()=>{it.done=c.checked;save();draw()};const s=document.createElement("span");s.textContent=it.text;const d=document.createElement("button");d.textContent="{{remove}}";d.onclick=()=>{items.splice(i,1);save();draw()};li.append(c,s,d);l.append(li)});
 $("count").textContent=items.length?items.filter(i=>!i.done).length+" {{left}}":"{{empty}}"}
function add(){const t=$("new").value.trim();if(!t){$("new").focus();return}items.push({text:t,done:false});$("new").value="";save();draw()}
$("add").onclick=add;$("new").onkeydown=e=>{if(e.key==="Enter")add()};draw();
</script>"#;

const TIP: &str = r#"<main><h1>{{title}}</h1>
<label for="bill">{{bill}}</label><input id="bill" type="number" min="0" step="any" value="50">
<div class="row"><div><label for="tip">{{tip_percent}}</label><input id="tip" type="number" min="0" step="any" value="10"></div><div><label for="people">{{people}}</label><input id="people" type="number" min="1" value="2"></div></div>
<div class="out" id="out"></div></main>
<script>
const $=i=>document.getElementById(i);
function go(){const b=parseFloat($("bill").value),t=parseFloat($("tip").value),p=parseInt($("people").value);if(isNaN(b)||isNaN(t)||!(p>=1)){$("out").textContent="{{enter_number}}";return}
 const tip=b*t/100;$("out").innerHTML="";[["{{tip}}",tip],["{{total}}",b+tip],["{{each}}",(b+tip)/p]].forEach(([n,v])=>{const d=document.createElement("div");d.textContent=n+": "+v.toFixed(2);$("out").append(d)})}
["bill","tip","people"].forEach(i=>$(i).oninput=go);go();
</script>"#;

const BMI: &str = r#"<main><h1>{{title}}</h1>
<div class="row"><div><label for="kg">{{weight_kg}}</label><input id="kg" type="number" min="0" step="any"></div><div><label for="cm">{{height_cm}}</label><input id="cm" type="number" min="0" step="any"></div></div>
<div class="out" id="out">{{enter_both}}</div><p class="note">{{bmi_note}}</p></main>
<script>
const $=i=>document.getElementById(i);
function go(){const k=parseFloat($("kg").value),c=parseFloat($("cm").value);if(!(k>0)||!(c>0)){$("out").textContent="{{enter_both}}";return}
 const b=k/((c/100)*(c/100));const w=b<18.5?"{{under}}":b<25?"{{normal}}":b<30?"{{over}}":"{{obese}}";$("out").textContent=b.toFixed(1)+": "+w}
$("kg").oninput=$("cm").oninput=go;
</script>"#;

const PASSWORD: &str = r#"<main><h1>{{title}}</h1>
<label for="len">{{length_label}}</label><input id="len" type="number" min="4" max="128" value="16">
<div class="row"><label><input type="checkbox" id="sym" checked style="width:auto"> {{symbols}}</label><label><input type="checkbox" id="num" checked style="width:auto"> {{numbers}}</label></div>
<div class="out" id="out" style="font-family:monospace"></div>
<div class="row"><button class="go" id="make">{{make}}</button><button id="copy">{{copy}}</button></div><p class="note">{{local_note}}</p></main>
<script>
const $=i=>document.getElementById(i);
function make(){const n=Math.min(128,Math.max(4,parseInt($("len").value)||16));let a="abcdefghijkmnopqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ";if($("num").checked)a+="23456789";if($("sym").checked)a+="!@#$%&*-_=+?";
 const r=new Uint32Array(n);crypto.getRandomValues(r);let s="";for(const v of r)s+=a[v%a.length];$("out").textContent=s}
$("make").onclick=make;$("copy").onclick=()=>{const b=$("copy");const t=$("out").textContent;const said=()=>{b.textContent="{{copied}}";setTimeout(()=>b.textContent="{{copy}}",1200)};try{navigator.clipboard.writeText(t).then(said,said)}catch(e){said()}};make();
</script>"#;

// The rate starts at the usual one (21 % in Spain, 20 % in much of Europe) and is the
// person's to change: the app cannot know theirs.
const VAT: &str = r#"<main><h1>{{title}}</h1>
<div class="row"><div><label for="price">{{price}}</label><input id="price" type="number" min="0" step="any" value="100"></div><div><label for="rate">{{vat_rate}}</label><input id="rate" type="number" min="0" step="any" value="{{start_rate}}"></div></div>
<div class="row"><label><input type="radio" name="kind" id="without" checked style="width:auto"> {{without_vat}}</label><label><input type="radio" name="kind" id="with" style="width:auto"> {{with_vat}}</label></div>
<div class="out" id="out"></div><p class="note">{{vat_note}}</p></main>
<script>
const $=i=>document.getElementById(i);
function go(){const p=parseFloat($("price").value),r=parseFloat($("rate").value);if(isNaN(p)||isNaN(r)){$("out").textContent="{{enter_number}}";return}
 const base=$("with").checked?p/(1+r/100):p,vat=base*r/100;$("out").innerHTML="";[["{{base}}",base],["{{vat}}",vat],["{{total}}",base+vat]].forEach(([n,v])=>{const d=document.createElement("div");d.textContent=n+": "+v.toFixed(2);$("out").append(d)})}
["price","rate","without","with"].forEach(i=>$(i).oninput=go);["without","with"].forEach(i=>$(i).onchange=go);go();
</script>"#;

const WORDS: &[(&str, &str, &str)] = &[
    ("cannot_divide", "Cannot divide by 0", "No se puede dividir entre 0"), ("check", "Check the sum", "Revisa la operación"),
    ("what", "Convert", "Qué convertir"), ("amount", "Amount", "Cantidad"), ("from", "From", "De"), ("to", "To", "A"), ("swap", "Swap", "Cambiar"),
    ("length", "Length", "Longitud"), ("weight", "Weight", "Peso"), ("volume", "Volume", "Volumen"), ("speed", "Speed", "Velocidad"), ("temperature", "Temperature", "Temperatura"),
    ("enter_number", "Enter a number", "Escribe un número"), ("rate_label", "Rate: 1 of the first is how many of the second", "Cambio: 1 de la primera son cuántas de la segunda"),
    ("rate_hint", "Today's rate", "El cambio de hoy"), ("rate_note", "This works offline, so it cannot know today's rate. Look it up and type it here.", "Esto funciona sin internet, así que no sabe el cambio de hoy. Búscalo y escríbelo aquí."),
    ("enter_rate", "Type the rate to see the result", "Escribe el cambio para ver el resultado"), ("when", "Date and time", "Fecha y hora"), ("days", "days", "días"), ("hours", "hours", "horas"), ("minutes", "minutes", "minutos"), ("seconds", "seconds", "segundos"),
    ("reached", "It's time!", "¡Ya ha llegado!"), ("start", "Start", "Empezar"), ("pause", "Pause", "Pausa"), ("reset", "Reset", "Reiniciar"), ("done", "Time!", "¡Tiempo!"), ("lap", "Lap", "Vuelta"),
    ("focus", "Focus", "Enfoque"), ("break_label", "Break", "Descanso"),
    ("add_hint", "Something to do", "Algo que hacer"), ("add", "Add", "Añadir"), ("remove", "Remove", "Quitar"), ("left", "still to do", "por hacer"), ("empty", "Nothing here yet", "Aún no hay nada"),
    ("bill", "Bill", "Cuenta"), ("tip_percent", "Tip %", "Propina %"), ("people", "People", "Personas"), ("tip", "Tip", "Propina"), ("total", "Total", "Total"), ("each", "Each person", "Cada persona"),
    ("weight_kg", "Weight (kg)", "Peso (kg)"), ("height_cm", "Height (cm)", "Altura (cm)"), ("enter_both", "Enter your weight and height", "Escribe tu peso y tu altura"),
    ("bmi_note", "These are the adult ranges of the World Health Organization. BMI is a rough guide and not a diagnosis.", "Son los rangos para adultos de la Organización Mundial de la Salud. El IMC es orientativo y no es un diagnóstico."),
    ("under", "underweight", "bajo peso"), ("normal", "healthy range", "rango saludable"), ("over", "overweight", "sobrepeso"), ("obese", "obesity", "obesidad"),
    ("length_label", "Length", "Longitud"), ("symbols", "Symbols", "Símbolos"), ("numbers", "Numbers", "Números"), ("make", "New password", "Nueva contraseña"), ("copy", "Copy", "Copiar"), ("copied", "Copied", "Copiada"),
    ("local_note", "Made on this computer. It is not sent anywhere.", "Creada en este ordenador. No se envía a ningún sitio."),
    ("price", "Price", "Precio"), ("vat_rate", "VAT %", "IVA %"), ("without_vat", "Price without VAT", "Precio sin IVA"), ("with_vat", "Price with VAT", "Precio con IVA"),
    ("base", "Before VAT", "Base imponible"), ("vat", "VAT", "IVA"), ("vat_note", "Check the rate for what you sell: it can be lower for some things.", "Comprueba el tipo de lo que vendes: para algunas cosas es más bajo."),
];

/// Which tool a message that asks for a page or tool is naming, if one of these fits.
fn tool_named(plain: &str) -> Option<&'static str> {
    let spaced = format!(" {plain} ");
    let has = |list: &[&str]| list.iter().any(|word| spaced.contains(word));
    if has(&[" tip ", " tips ", " propina ", " propinas "]) && has(&[" calculator ", " calculadora ", " splitter ", " split ", " dividir ", " repartir "]) {
        return Some("tip");
    }
    if has(&[" iva ", " vat ", " sales tax "]) && has(&[" calculator ", " calculadora ", " calcular ", " calculate ", " calcula ", " calculame "]) {
        return Some("vat");
    }
    if has(&[" bmi ", " imc ", " body mass ", " masa corporal "]) {
        return Some("bmi");
    }
    if has(&[" password ", " passwords ", " contrasena ", " contrasenas ", " clave ", " claves "]) && has(&[" generator ", " generador ", " generate ", " genera ", " generame "]) {
        return Some("password");
    }
    if has(&[" to do list ", " todo list ", " to-do list ", " lista de tareas ", " lista de cosas "]) {
        return Some("todo");
    }
    if has(&[" stopwatch ", " cronometro "]) {
        return Some("stopwatch");
    }
    if has(&[" countdown ", " cuenta atras ", " cuenta regresiva "]) {
        return Some("countdown");
    }
    if has(&[" pomodoro "]) {
        return Some("pomodoro");
    }
    if has(&[" timer ", " temporizador "]) {
        return Some("timer");
    }
    if has(&[" converter ", " conversor ", " convertidor "]) {
        const MONEY: &[&str] = &[
            " currency ", " currencies ", " moneda ", " monedas ", " divisa ", " divisas ", " euro ", " euros ", " dollar ", " dollars ", " dolar ", " dolares ", " peso ", " pesos ", " yen ", " yenes ", " libras esterlinas ", " sterling ", " money ", " dinero ",
        ];
        // "Peso" is a weight too, in Spanish: with kilos it is one.
        if has(MONEY) && !has(&[" kg ", " kilos ", " gramos ", " libras ", " pounds "]) {
            return Some("currency");
        }
        const UNITS: &[&str] = &[
            " unit ", " units ", " unidad ", " unidades ", " km ", " kilometers ", " kilometres ", " kilometros ", " miles ", " millas ", " kg ", " kilos ", " pounds ", " libras ", " gramos ", " grams ", " meters ", " metres ", " metros ", " feet ", " pies ", " inches ", " pulgadas ", " cm ", " celsius ", " fahrenheit ", " temperature ", " temperatura ", " length ", " longitud ", " weight ", " peso ", " liters ", " litros ", " speed ", " velocidad ",
        ];
        // With no kind named, a converter of units is what the word means.
        return (has(UNITS) || !has(&[" file ", " files ", " archivo ", " archivos ", " pdf ", " video ", " audio ", " image ", " imagen ", " text ", " texto ", " binary ", " binario "])).then_some("units");
    }
    // A plain calculator only: a mortgage or a loan calculator has a job of its own.
    for at in [spaced.find(" calculator "), spaced.find(" calculadora ")].into_iter().flatten() {
        let before = spaced[..at].split(' ').filter(|w| !w.is_empty()).next_back().unwrap_or("");
        let after_at = spaced[at + 1..].find(' ').map(|len| at + 1 + len).unwrap_or(spaced.len());
        let after = spaced[after_at..].split(' ').find(|w| !w.is_empty()).unwrap_or("");
        let plain_before = matches!(before, "" | "a" | "me" | "simple" | "basic" | "una" | "un" | "small" | "little" | "working" | "normal" | "basica" | "sencilla" | "pequena" | "the" | "need" | "want" | "make" | "build" | "create" | "hazme" | "haz" | "crea" | "creame" | "quiero" | "necesito" | "dame" | "give");
        let plain_after = matches!(after, "" | "please" | "pls" | "porfa" | "simple" | "basica" | "sencilla" | "with" | "con" | "that" | "que" | "app" | "page" | "web" | "for" | "por" | "para");
        let job = [" mortgage ", " loan ", " hipoteca ", " prestamo ", " iva ", " tax ", " impuesto ", " interest ", " interes ", " age ", " edad ", " calorie ", " calorias ", " salary ", " sueldo ", " scientific ", " cientifica ", " graphing ", " for my ", " para mi "].iter().any(|word| spaced.contains(word));
        if plain_before && plain_after && !job {
            return Some("calculator");
        }
    }
    None
}

/// The tool this chat message asks for, if the app has it.
pub fn tool_asked(message: &str) -> Option<&'static str> {
    if !crate::site_kit::chat_asks_for_a_web(message) {
        return None;
    }
    tool_named(&crate::routing::normalize(message))
}

/// A word of the request only Spanish uses: "calculadora" alone has little else to tell by.
pub fn word_is_spanish(message: &str) -> bool {
    let plain = crate::routing::normalize(message);
    ["calculadora", "conversor", "convertidor", "temporizador", "cronometro", "cuenta atras", "cuenta regresiva", "lista de", "contrasena", "generador", "hazme", "crea ", "quiero", "necesito"].iter().any(|word| plain.contains(word))
}

/// A focus/break minute pair such as "25/5" or "50/10" for a Pomodoro timer (defaults to 25/5).
fn pomodoro_pair(message: &str) -> (u32, u32) {
    for raw in message.split_whitespace() {
        let token = raw.trim_matches(|c: char| !c.is_ascii_digit() && c != '/');
        if let Some((a, b)) = token.split_once('/') {
            if let (Ok(focus), Ok(brk)) = (a.parse::<u32>(), b.parse::<u32>()) {
                if (1..=180).contains(&focus) && (1..=60).contains(&brk) {
                    return (focus, brk);
                }
            }
        }
    }
    (25, 5)
}

/// A number of minutes the message gives: "temporizador de 25 minutos", "25/5 minute timer".
fn minutes_in(message: &str) -> u32 {
    for raw in message.split_whitespace() {
        let token = raw.trim_matches(|c: char| !c.is_ascii_digit() && c != '/');
        if let Some((a, _)) = token.split_once('/') {
            if let Ok(focus) = a.parse::<u32>() {
                if (1..=1440).contains(&focus) {
                    return focus;
                }
            }
        }
    }
    let plain = crate::routing::normalize(message);
    let words: Vec<&str> = plain.split(' ').collect();
    words
        .windows(2)
        .find_map(|pair| matches!(pair[1], "min" | "mins" | "minute" | "minutes" | "minuto" | "minutos").then(|| pair[0].parse().ok()).flatten())
        .filter(|minutes: &u32| *minutes <= 1440)
        .unwrap_or(5)
}

/// The title and the whole page for a tool.
pub fn page(tool: &str, message: &str, spanish: bool) -> Option<(String, String)> {
    let (body, en, es) = match tool {
        "calculator" => (CALCULATOR, "Calculator", "Calculadora"),
        "units" => (UNITS, "Unit converter", "Conversor de unidades"),
        "currency" => (CURRENCY, "Currency converter", "Conversor de divisas"),
        "countdown" => (COUNTDOWN, "Countdown", "Cuenta atrás"),
        "pomodoro" => (POMODORO, "Pomodoro Timer", "Temporizador Pomodoro"),
        "timer" => (TIMER, "Timer", "Temporizador"),
        "stopwatch" => (STOPWATCH, "Stopwatch", "Cronómetro"),
        "todo" => (TODO, "To-do list", "Lista de tareas"),
        "tip" => (TIP, "Tip splitter", "Dividir la cuenta"),
        "bmi" => (BMI, "BMI calculator", "Calculadora de IMC"),
        "password" => (PASSWORD, "Password generator", "Generador de contraseñas"),
        "vat" => (VAT, "VAT calculator", "Calculadora de IVA"),
        _ => return None,
    };
    let (focus_m, break_m) = pomodoro_pair(message);
    let title = if spanish { es } else { en };
    let mut filled = body
        .replace("{{title}}", title)
        .replace("{{start_minutes}}", &minutes_in(message).to_string())
        .replace("{{focus_minutes}}", &focus_m.to_string())
        .replace("{{break_minutes}}", &break_m.to_string())
        .replace("{{start_rate}}", if spanish { "21" } else { "20" });
    for (key, en, es) in WORDS {
        let word = if spanish { es } else { en };
        // In UNITS the kinds are keys of an object: they stay valid however they read.
        filled = filled.replace(&format!(" {{{{{key}}}}}:"), &format!(" {}:", serde_json::json!(word)));
        filled = filled.replace(&format!(",{{{{{key}}}}}:"), &format!(",{}:", serde_json::json!(word)));
        filled = filled.replace(&format!("{{{{{key}}}}}"), word);
    }
    let lang = if spanish { "es" } else { "en" };
    Some((title.to_string(), format!("<!DOCTYPE html>\n<html lang=\"{lang}\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>{title}</title><style>{STYLE}</style></head><body>{filled}</body></html>")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tool_is_named_only_when_it_is_really_asked_for() {
        for (asked, tool) in [
            ("make me a calculator", "calculator"),
            ("calculadora", "calculator"),
            ("hazme una calculadora sencilla", "calculator"),
            ("length converter inches to cm", "units"),
            ("conversor de grados celsius a fahrenheit", "units"),
            ("crea un conversor de pesos a dolares", "currency"),
            ("calculadora del iva para facturas", "vat"),
            ("a vat calculator for my invoices", "vat"),
            ("countdown to the summer holidays", "countdown"),
            ("timer for my pasta", "timer"),
            ("cronometro con vueltas", "stopwatch"),
            ("lista de tareas para anadir y borrar", "todo"),
            ("build a tip calculator", "tip"),
            ("calculadora de imc", "bmi"),
            ("generador de contrasenas seguras", "password"),
        ] {
            assert_eq!(tool_asked(asked), Some(tool), "{asked}");
        }
        for not in [
            "make me a mortgage calculator",
            "calculadora de hipoteca",
            "make a pdf converter",
            "which calculator should i buy",
            "how do i convert km to miles",
            "what is my bmi if i weigh 70 kilos",
            "write a python timer",
            "lista de tareas para limpiar la casa",
        ] {
            assert_eq!(tool_asked(not), None, "{not}");
        }
    }

    #[test]
    fn every_tool_is_a_whole_page_with_nothing_left_to_fill_in() {
        for tool in ["calculator", "units", "currency", "countdown", "pomodoro", "timer", "stopwatch", "todo", "tip", "bmi", "password", "vat"] {
            for spanish in [false, true] {
                let (title, html) = page(tool, "", spanish).unwrap();
                assert!(!title.is_empty());
                assert!(html.starts_with("<!DOCTYPE html>") && html.ends_with("</html>"));
                assert!(!html.contains("{{"), "{tool}: {}", &html[html.find("{{").unwrap()..][..30]);
            }
        }
        assert!(page("timer", "temporizador de 25 minutos", true).unwrap().1.contains("value=\"25\""));
        assert_eq!(tool_asked("make a pomodoro timer with 25/5 toggle"), Some("pomodoro"));
        let (_, pomo_html) = page("pomodoro", "pomodoro 50/10 timer", false).unwrap();
        assert!(pomo_html.contains("Focus (50m)") && pomo_html.contains("Break (10m)"), "{pomo_html}");
    }
}
