function canDiscard(t){
  return t!==active&&t.asleep&&!t.pinned&&!t.busy&&tabs.includes(t);
}
function armDiscard(t){
  clearTimeout(t.sleepTimer);
  if(!prefs.eco||![0.25,1,5,15,30].includes(prefs.discardMinutes)||!canDiscard(t))return;
  t.sleepTimer=setTimeout(()=>{
    if(prefs.eco&&canDiscard(t))send('unload',{ids:[t.id],confirmed:true});
  },prefs.discardMinutes*60000);
}
function currentHost(){
  try{return new URL(active.url).hostname.replace(/\.$/,'')}catch{return ''}
}
function allowed(){return prefs.allow.includes(currentHost())}
function applyRules(){send('rules',{shield:prefs.shield,allow:prefs.allow})}
let pendingShield=0;
function refreshShield(){
  if(!pendingShield)pendingShield=requestAnimationFrame(()=>{
    pendingShield=0;
    paintShield();
    const label=$('#hit-count');
    if(label)label.textContent=active.blocked||0;
  });
}
function paintShield(){
  const b=action('shield'),disabled=!prefs.shield||allowed(),count=active.blocked||0;
  const name=disabled?'shieldOff':'shield';
  if(b.dataset.mark!==name){b.dataset.mark=name;b.firstChild.innerHTML=icon(name)}
  b.lastChild.hidden=disabled||!count;
  b.lastChild.textContent=count>99?'99+':count;
  b.title=disabled?'Блокировка отключена':'Реклама и трекеры · Заблокировано '+count;
}
function toolsPanel(add,para,line,list){
  const on=v=>v?'Вкл.':'Выкл.';
  const toggle=(mark,label,key,fn)=>add(mark,label,on(prefs[key]),()=>{
    prefs[key]=!prefs[key];fn?.();save();sidebar();
  });
  if(panel==='organize'){organize(list,add,para,line);return true}
  if(panel==='privacy'){
    para('Вкладки этого окна открываются в отдельном профиле InPrivate. История, изменения закладок и настройки этого окна не записываются в профиль Mono.');
    para('Закройте все приватные окна для завершения сеанса. Загруженные файлы останутся на диске. Режим не скрывает ваш адрес от сайтов и сети.');
    return true;
  }
  if(panel==='shield'){
    toggle('shield','Реклама и трекеры','shield',()=>{applyRules();paintShield()});
    para('Локальный список содержит '+domainCount+' доменов и охватывает их поддомены. Для применения к уже загруженной странице обновите её.');
    if(active.url){
      line();
      const site=document.createElement('div');site.className='site';site.textContent=currentHost();list.append(site);
      const number=document.createElement('strong');number.id='hit-count';
      number.textContent=active.blocked||0;list.append(number);para('запросов заблокировано на этой странице');
      add('globe',allowed()?'Убрать из исключений':'Добавить в исключения','',()=>{
        const host=currentHost();if(!host)return;
        prefs.allow=allowed()?prefs.allow.filter(d=>d!==host):[...prefs.allow,host];
        applyRules();save();sidebar();paintShield();
      });
      add('reload','Обновить страницу','Ctrl+R',()=>{run('dismiss');send('reload',{id:active.id})});
    }
    if(prefs.allow.length){
      line();para('Исключения');
      for(const host of prefs.allow)add('cross',host,'',()=>{
        prefs.allow=prefs.allow.filter(h=>h!==host);applyRules();paintShield();save();sidebar();
      });
    }
    return true;
  }
  if(panel==='passwords'){
    if(incognito){para('В этом окне обычный профиль и сохранение паролей недоступны.');return true}
    add('key','Предлагать сохранение',on(prefs.passwords),()=>send('passwords',{enabled:!prefs.passwords}));
    para('При входе на сайт WebView2 сможет предложить сохранить или обновить пароль. Вы решаете, принимать ли предложение.');
    para('Сохранённые логины и пароли подставляются движком даже после отключения новых предложений. Mono не показывает и не экспортирует список паролей.');
    line();
    add('trash','Удалить сохранённые пароли','',function(){
      this.textContent='Да, удалить все пароли Mono';
      this.classList.add('confirm');
      this.onclick=()=>{this.disabled=true;send('clear-passwords',{confirmed:true})};
    });
    para('Удаление затронет все пароли в обычном профиле Mono. Отменить его нельзя.');
    return true;
  }
  if(panel==='memory'){
    const candidates=tabs.filter(canDiscard);
    add('leaf','Экономия памяти',on(prefs.eco),()=>run('eco'));
    para('Через 10–12 секунд вкладки без звука могут уснуть. Для быстрого возврата Mono оставляет последнюю фоновую страницу в памяти и просит Windows сократить расход ОЗУ у остальных.');
    line();
    const stats=document.createElement('div');stats.className='stats';
    const loaded=tabs.filter(t=>t.url&&!t.deferred&&!t.asleep).length;
    for(const [n,s] of [[loaded,'В работе'],[tabs.filter(t=>t.asleep).length,'Во сне'],[tabs.filter(t=>t.deferred).length,'Выгружено']]){
      const cell=document.createElement('div');cell.innerHTML='<b>'+n+'</b>'+s;stats.append(cell);
    }
    list.append(stats);
    add('sleep','Выгрузить спящие вкладки',String(candidates.length),function(){
      if(!candidates.length)return;
      this.textContent='Подтвердить выгрузку · '+candidates.length;
      this.classList.add('confirm');
      this.onclick=()=>send('unload',{ids:candidates.map(t=>t.id),confirmed:true});
    });
    list.lastChild.disabled=!candidates.length;
    const label=document.createElement('label');label.textContent='Выгрузка после перехода в сон';
    const timer=document.createElement('select');
    for(const [minutes,title] of [[0,'Только вручную'],[0.25,'Через 15 секунд'],[1,'Через 1 минуту'],[5,'Через 5 минут'],[15,'Через 15 минут'],[30,'Через 30 минут']]){
      timer.add(new Option(title,String(minutes),false,minutes===prefs.discardMinutes));
    }
    timer.disabled=!prefs.eco;
    timer.onchange=()=>{prefs.discardMinutes=Number(timer.value);tabs.forEach(armDiscard);save()};
    label.append(timer);list.append(label);
    para('Выгрузка освобождает память. При возврате сайт загрузится заново, текст форм и позиция прокрутки могут потеряться. Закреплённые вкладки останутся.');
    return true;
  }
  return false;
}
