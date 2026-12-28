'use strict';
const $=s=>document.querySelector(s), action=a=>$('[data-action="'+a+'"]');
const send=(op,data={})=>chrome.webview.postMessage({op,...data});
const sites=['YouTube','GitHub','Wikipedia','Telegram','Reddit'];
const defaults=sites.map((name,i)=>({name,url:'https://'+['www.youtube.com','github.com','ru.wikipedia.org','web.telegram.org','www.reddit.com'][i]+'/'}));
const engines={Google:'https://www.google.com/search?q=',Яндекс:'https://yandex.ru/search/?text=',DuckDuckGo:'https://duckduckgo.com/?q='};
let updates=false,updateStatus="";
let incognito=false,domainCount=0,lastPanel='';
let prefs={autoUpdate:true,updateUrl:"",discardMinutes:0,motion:true,shield:true,allow:[],passwords:false,pins:[],restore:false,session:null,engine:'Google',links:defaults.slice(),eco:true,portrait:true,bookmarks:[],history:[]};
let tabs=[],active,next=0,closed=[],panel='',editing=-1,toastTimer;
const addr=$('#address'), query=$('#query');
document.querySelectorAll('[data-icon]').forEach(b=>b.innerHTML=icon(b.dataset.icon));
function note(s,undo){
  $('#toast').textContent=s;$('#toast').hidden=false;
  if(undo){
    const btn=document.createElement('button');btn.textContent='Отменить';
    btn.onclick=()=>{clearTimeout(toastTimer);$('#toast').hidden=true;undo()};
    $('#toast').append(btn);
  }
  clearTimeout(toastTimer);toastTimer=setTimeout(()=>$('#toast').hidden=true,undo?6000:2500);
}
function tabData({title,url,pinned,group}){return {title,url,pinned:!!pinned,group:group||''}}
function currentSession(){
  return {active:tabs.indexOf(active),tabs:tabs.map(tabData)};
}
function save(){
  if(incognito)return;
  prefs.pins=tabs.filter(t=>t.pinned).map(tabData);
  prefs.session=prefs.restore?currentSession():null;
  send('save',{data:prefs});
}
const portrait=$('#portrait'), originalPicture=portrait.src, picker=$('#picture-file');
let pendingPicture=null, customPicture=false;
function showPicture(data){
  customPicture=!!data;
  portrait.src=data||originalPicture;
}
function applyPicture(data){
  if(pendingPicture!==null)return;
  pendingPicture=data;
  if(incognito)finishPicture(true);
  else send('picture',{data});
}
function finishPicture(ok){
  const data=pendingPicture;pendingPicture=null;
  if(!ok){note('Не удалось сохранить изображение');return}
  showPicture(data);
  prefs.portrait=true;settings();save();
  if(panel==='settings')sidebar();
  note(data?'Фон изменён':'Стандартный фон восстановлен');
}
async function choosePicture(file){
  if(!file)return;
  if(!['image/jpeg','image/png','image/webp'].includes(file.type)||file.size>20*1024*1024){
    note('Выберите JPG, PNG или WebP до 20 МБ');return;
  }
  let bitmap;
  try{
    bitmap=await createImageBitmap(file);
    const scale=Math.min(1,1440/Math.max(bitmap.width,bitmap.height));
    const canvas=document.createElement('canvas');
    canvas.width=Math.max(1,Math.round(bitmap.width*scale));
    canvas.height=Math.max(1,Math.round(bitmap.height*scale));
    const ctx=canvas.getContext('2d',{alpha:false});
    ctx.fillStyle='#121212';ctx.fillRect(0,0,canvas.width,canvas.height);
    ctx.filter='grayscale(1)';
    ctx.drawImage(bitmap,0,0,canvas.width,canvas.height);
    let data=canvas.toDataURL('image/jpeg',.88);
    if(data.length>1500000)data=canvas.toDataURL('image/jpeg',.65);
    if(data.length>1500000||!data.startsWith('data:image/jpeg;'))throw Error();
    applyPicture(data);
  }catch{note('Не удалось открыть изображение')}
  finally{bitmap?.close()}
}
picker.onchange=()=>{const file=picker.files[0];picker.value='';choosePicture(file)};
function start(data){
  Object.assign(prefs,data);
  if(!Object.hasOwn(engines,prefs.engine))prefs.engine='Google';
  settings();
  applyRules();
  const session=prefs.restore&&prefs.session?.tabs?.length?prefs.session:{active:0,tabs:prefs.pins};
  if(!Array.isArray(session.tabs)||!session.tabs.length){newTab();return}
  tabs=session.tabs.map(item=>{
    const url=urlFor(item.url||'',false);
    return {id:++next,url,title:url?item.title:'',deferred:!!url,pinned:!!item.pinned,group:item.group||''};
  });
  const chosen=tabs[session.active]||tabs[0];normalize();select(chosen);
}
function urlFor(raw,search=true){
  const s=raw.trim();
  if(!s)return '';
  const local=/^(localhost|127\.\d+\.\d+\.\d+|\[::1\])([:/?#]|$)/i.test(s);
  const scheme=/^https?:\/\//i.test(s);
  if(scheme||local||/^[^\s/:?#]+\.[^\s/:?#]+([:/?#]|$)/.test(s)){
    try{
      const url=new URL(scheme?s:(local?'http://':'https://')+s);
      if(['https:','http:'].includes(url.protocol)&&!url.username&&!url.password)return url.href;
    }catch{}
    return '';
  }
  if(!search||/^[a-z][a-z\d+.-]*:/i.test(s))return '';
  return engines[prefs.engine]+encodeURIComponent(s);
}
function newTab(url='',background=false){
  const t={id:++next,url,title:'',deferred:!!url&&background&&prefs.eco,busy:!!url&&(!background||!prefs.eco)};
  tabs.push(t);
  if(!background||!active) select(t);
  else render();
  if(url&&!t.deferred)send('visit',{id:t.id,url});
}
function select(t){
  const old=active;
  clearTimeout(t.sleepTimer);
  if(old)old.draft=query.value;
  active=t;collapsed.delete(t.group);panel='';addr.blur();query.value=t.draft||'';addr.value=t.url;
  send('show',{id:t.id});
  if(t.deferred){t.deferred=false;t.busy=true;send('visit',{id:t.id,url:t.url})}
  render();
  revealActive();
  if(old!==t&&!t.url){
    const section=$('section');
    section.getAnimations().forEach(a=>a.cancel());
    animate(section,[{opacity:old?.url ? 0 : .76,translate:'0 9px'},{opacity:1,translate:'0 0'}],260);
  }
}
function closeTab(t){
  const i=tabs.indexOf(t);
  if(i<0)return;
  if(t.url){closed.unshift(tabData(t));closed.length=Math.min(25,closed.length)}
  clearTimeout(t.sleepTimer);
  tabs.splice(i,1);send('close',{id:t.id});
  if(!tabs.length)newTab();
  else if(t===active)select(tabs[Math.min(i,tabs.length-1)]);
  else render();
}
function visit(raw){
  const url=urlFor(raw);
  if(!url){if(raw.trim())note('Проверьте адрес сайта');return}
  Object.assign(active,{url,title:'',busy:true,favicon:null});
  select(active);send('visit',{id:active.id,url});
}
function settings(){
  query.placeholder='Поиск в '+prefs.engine+' или введите адрес';
  action('eco').innerHTML=icon('leaf')+(prefs.eco?'Экономия памяти':'Экономия отключена');
  action('eco').title='Управление памятью и спящими вкладками';
  document.body.classList.toggle('still',!prefs.motion);
  $('#incognito').hidden=$('#private-copy').hidden=!incognito;
  $('#home').classList.toggle('plain',!prefs.portrait);
  send('eco',{enabled:prefs.eco});
  renderShortcuts();
}
function renderShortcuts(){
  clearShortcutDrag();
  $('#links').replaceChildren();
  [...prefs.links,null].forEach((site,i)=>{
    const b=document.createElement('button');b.className='shortcut';
    b.innerHTML='<i>'+(site?'':icon('plus'))+'</i><span></span>';
    if(site)paintShortcut(b,site);
    b.lastChild.textContent=site?.name||'Добавить';
    b.title=site?site.url+' · Правая кнопка — изменить':'Добавить ярлык';
    b.onclick=e=>site?(e.ctrlKey?newTab(site.url,true):visit(site.url)):edit(-1);
    b.oncontextmenu=e=>{e.preventDefault();if(site) edit(i)};
    b.onauxclick=e=>{if(site&&e.button===1)newTab(site.url,true)};
    const wrap=document.createElement('div');wrap.className='link-wrap';wrap.append(b);
    wireDrop(wrap,site);
    if(site){
      wireShortcut(wrap,b,site,i);
      const del=document.createElement('button');del.className='delete-shortcut';
      del.title='Удалить ярлык «'+site.name+'»';del.setAttribute('aria-label',del.title);
      del.innerHTML=icon('cross');del.onclick=()=>removeShortcut(i);wrap.append(del);
    }else b.classList.add('add-shortcut');
    $('#links').append(wrap);
  });
}
function edit(i){
  editing=i;
  $('dialog h2').textContent=i<0?'Новый ярлык':'Изменить ярлык';
  $('#remove').hidden=i<0;$('#label').value=prefs.links[i]?.name||'';
  $('#link').value=prefs.links[i]?.url||'';$('#error').textContent='';
  $('#edit .primary').textContent=i<0?'Добавить':'Сохранить';
  $('#link').removeAttribute('aria-invalid');
  $('dialog').showModal();$('#label').focus();$('#label').select();
}
$('#edit').onsubmit=e=>{
  e.preventDefault();
  const url=urlFor($('#link').value,false);
  if(!url){$('#error').textContent='Введите адрес сайта, например example.com';$('#link').setAttribute('aria-invalid','true');$('#link').focus();return}
  const name=$('#label').value.trim()||new URL(url).hostname.replace(/^www\./,'').slice(0,26);
  prefs.links[editing<0?prefs.links.length:editing]={name,url};
  pruneShortcutIcons();
  const tab=tabs.find(t=>t.favicon&&shortcutOrigin(t.url)===shortcutOrigin(url));
  if(tab)rememberShortcut(url,tab.favicon);
  $('dialog').close();renderShortcuts();save();
};
$('#link').oninput=()=>{$('#error').textContent='';$('#link').removeAttribute('aria-invalid')};
function removeShortcut(i){
  if(i<0||i>=prefs.links.length)return;
  const [site]=prefs.links.splice(i,1);
  const origin=shortcutOrigin(site.url),png=prefs.shortcutIcons?.[origin];
  pruneShortcutIcons();renderShortcuts();save();
  note('Ярлык удалён',()=>{
    prefs.links.splice(i,0,site);
    if(png)prefs.shortcutIcons[origin]=png;
    renderShortcuts();save();
  });
}
$('#remove').onclick=()=>{$('dialog').close();removeShortcut(editing)};
const saved=()=>prefs.bookmarks.some(b=>b.url===active.url);
// Coalesce title, history and navigation updates before the next paint.
// Tab commands remain synchronous so that keyboard focus never lags.
let pendingPaint=0;
const changedTabs=new Set();
function queuePaint(t){
  changedTabs.add(t);
  if(!pendingPaint)pendingPaint=requestAnimationFrame(()=>{
    pendingPaint=0;
    for(const item of changedTabs){
      const el=document.querySelector('#tabs [data-key="t'+item.id+'"]');
      if(el)paintTab(el,item);
    }
    render(true);
    changedTabs.clear();
  });
}
function render(backgroundEvent=false){
  const t=active;
  if(!incognito){
    const previous=prefs.restore?prefs.session:prefs.pins;
    const now=prefs.restore?currentSession():tabs.filter(t=>t.pinned).map(tabData);
    if(JSON.stringify(previous)!==JSON.stringify(now))save();
  }
  if(backgroundEvent&&!changedTabs.has(t)){
    if(['tabs','memory','history'].includes(panel))sidebar();
    return;
  }
  paintStore();
  $('#home').hidden=!!t.url;
  $('#loading').hidden=!t.url;
  document.body.classList.toggle('busy',!!t.busy);
  if(!backgroundEvent)strip();paintShield();
  if(document.activeElement!==addr)addr.value=t.url;
  $('#kind').innerHTML=icon(!t.url?'search':t.url.startsWith('https:')?'lock':'warning');
  action('star').innerHTML=icon('star',saved());
  action('star').title=saved()?'Удалить закладку (Ctrl+D)':'Добавить в закладки (Ctrl+D)';
  action('star').disabled=!t.url;
  action('reload').innerHTML=icon(t.busy?'cross':'reload');
  action('back').disabled=!t.back;action('forward').disabled=!t.forward;
  if(lastPanel!==panel||(!backgroundEvent&&panel)||['tabs','memory','shield','history','bookmarks'].includes(panel))sidebar();
}
const names={extensions:'Расширения',shield:'Защита от рекламы',passwords:'Менеджер паролей',memory:'Память',organize:'Управление вкладкой',privacy:'Инкогнито',menu:'Меню',bookmarks:'Закладки',history:'История',settings:'Настройки',tabs:'Вкладки'};
function sidebar(){
  const changed=lastPanel!==panel;
  const oldTop=changed?0:$('#items').scrollTop;
  $('aside').hidden=!panel;
  document.body.classList.toggle('panel',!!panel);
  if(!!lastPanel!==!!panel)send('panel',{open:!!panel});
  if(changed&&panel){
    const box=$('aside');
    box.getAnimations().forEach(a=>a.cancel());
    animate(box,[{opacity:.45,transform:'translateX(20px)'},{opacity:1,transform:'none'}],210);
  }
  lastPanel=panel;
  if(!panel)return;
  $('aside h2').textContent=names[panel];
  const list=$('#items');list.replaceChildren();
  if(oldTop)queueMicrotask(()=>list.scrollTop=oldTop);
  function add(mark,title,key,fn){
    const b=document.createElement('button');
    b.innerHTML=icon(mark);b.append(title);
    if(key){const k=document.createElement('kbd');k.textContent=key;b.append(k)}
    b.onclick=fn;list.append(b);
  }
  function para(s){const p=document.createElement('p');p.textContent=s;list.append(p)}
  function line(){list.append(document.createElement('hr'))}
  if(panel==='extensions'){extensionPanel(add,para,line,list);return}
  if(toolsPanel(add,para,line,list))return;
  if(panel==='menu'){
    for(const [cmd,mark,label,key] of [
      ['new','plus','Новая вкладка','Ctrl+T'],['private','private','Окно инкогнито','Ctrl+Shift+N'],['restore','restore','Вернуть вкладку','Ctrl+Shift+T'],
      ['tabs','globe','Все вкладки',''],['bookmarks','bookmark','Закладки','Ctrl+Shift+O'],
      ['history','history','История','Ctrl+H'],['downloads','download','Загрузки','Ctrl+J'],
      ['shield','shield','Реклама и трекеры',''],['passwords','key','Менеджер паролей',''],
      ['extensions','puzzle','Расширения',''],['memory','leaf','Память',''],['settings','tune','Настройки','']]){
      add(mark,label,key,()=>run(cmd));
      if(cmd==='tabs'||cmd==='downloads')line();
    }
  }else if(panel==='settings'){
    const label=document.createElement('label');label.textContent='Поисковая система';
    const select=document.createElement('select');
    Object.keys(engines).forEach(e=>select.add(new Option(e,e,false,e===prefs.engine)));
    select.onchange=()=>{prefs.engine=select.value;settings();save()};
    label.append(select);list.append(label);line();
    add('leaf','Экономия памяти',prefs.eco?'Вкл.':'Выкл.',()=>run('memory'));
    add('shield','Реклама и трекеры',prefs.shield?'Вкл.':'Выкл.',()=>run('shield'));
    add('key','Менеджер паролей','',()=>run('passwords'));
    add('motion','Плавные переходы',prefs.motion?'Вкл.':'Выкл.',()=>{prefs.motion=!prefs.motion;settings();save();sidebar()});
    line();
    if(!incognito){add('restore','Восстановить вкладки',prefs.restore?'Вкл.':'Выкл.',()=>{prefs.restore=!prefs.restore;save();sidebar()});
    para('При запуске загружается только активная вкладка. Остальные откроются, когда вы их выберете.');}else para('Настройки этого окна действуют до его закрытия.');
    line();
    add('tune','Фон на главной',prefs.portrait?'Вкл.':'Выкл.',()=>{prefs.portrait=!prefs.portrait;settings();save();sidebar()});
    add('plus','Выбрать изображение','',()=>picker.click());
    if(customPicture)add('restore','Вернуть стандартный фон','',()=>applyPicture(''));
    para('JPG, PNG или WebP до 20 МБ. Изображение станет чёрно-белым и появится слева.');
    line();
    para('Перетащите ярлык мышью или используйте Shift и стрелки ← →. Правый щелчок открывает редактирование.');
    line();para('Mono 0.7.2  ·  Rust + WebView2');
    if(updates){
      add('restore','Автообновление',prefs.autoUpdate?'Вкл.':'Выкл.',()=>{prefs.autoUpdate=!prefs.autoUpdate;save();sidebar()});
      if(prefs.autoUpdate){
        para('Проверка после закрытия Mono. По умолчанию используется GitHub Releases. Для этого оставьте поле пустым.');
        const box=document.createElement('input');
        box.type='url';box.placeholder='GitHub · mono-browser-releases';box.value=prefs.updateUrl;
        box.setAttribute('aria-label','Адрес каталога обновлений');
        const label=document.createElement('label');label.className='group-edit';label.append(box);list.append(label);
        add('check','Сохранить адрес','',()=>{
          let value=box.value.trim();
          if(value){
            try{
              const url=new URL(value);
              if(url.protocol!=='https:'||url.username||url.password||url.search||url.hash)throw Error();
              if(!url.pathname.endsWith('/'))url.pathname+='/';
              value=url.href;
            }catch{note('Укажите HTTPS-адрес папки');return}
          }
          prefs.updateUrl=value;save();box.value=value;note(value?'Адрес сохранён':'Включён канал GitHub');
        });
        if(updateStatus)para(updateStatus);
      }
    }else if(!incognito)para('Автообновление доступно в установленной версии.');
  }else{
    const rows=panel==='tabs'?tabs:prefs[panel];
    if(panel==='tabs')para('Нажмите на значок справа от названия или правой кнопкой по вкладке, чтобы закрепить её или создать группу.');
    if(panel==='history'&&incognito){para('В режиме инкогнито история не сохраняется.');return}
    if(!rows.length)para(panel==='history'?'История пока пуста':'Нажмите на звезду в адресной строке, чтобы сохранить сайт.');
    if(panel==='history'&&rows.length){
      add('cross','Очистить историю','',function(){
        this.textContent='Подтвердить удаление';
        this.onclick=()=>{prefs.history=[];save();sidebar()};
      });line();
    }
    for(const r of rows){
      const row=document.createElement('div');row.className='row';
      row.innerHTML='<button>'+icon(r===active?'check':r.asleep?'sleep':'globe')+'<span><b></b><small></small></span></button><button title="Удалить">'+icon('cross')+'</button>';
      row.querySelector('b').textContent=r.title||r.url||'Новая вкладка';
      row.querySelector('small').textContent=(r.pinned?'Закреплено · ':r.group?r.group+' · ':'')+r.url;
      if(panel==='tabs'){
        const options=document.createElement('button');
        options.title='Закрепить или сгруппировать';options.innerHTML=icon('dots');
        options.onclick=()=>tabOptions(r);row.insertBefore(options,row.lastChild);
      }
      row.firstChild.onclick=e=>panel==='tabs'?select(r):e.ctrlKey?newTab(r.url,true):visit(r.url);
      row.firstChild.onauxclick=e=>{if(e.button===1&&panel!=='tabs')newTab(r.url,true)};
      row.lastChild.onclick=()=>{
        if(panel==='tabs')closeTab(r);
        else{rows.splice(rows.indexOf(r),1);save();render()}
      };
      list.append(row);
    }
  }
}
function run(cmd){
  if($('dialog').open){if(cmd==='cancel'||cmd==='dismiss')$('dialog').close();return}
  if(cmd==='extensions'&&!incognito){extCommand('list');extCommand('memory')}
  if(Object.hasOwn(names,cmd)){panel=panel===cmd?'':cmd;sidebar();return}
  const id=active.id;
  if(/^[1-9]$/.test(cmd)){
    const t=cmd==='9'?tabs.at(-1):tabs[Number(cmd)-1];
    if(t)select(t);
    return;
  }
  switch(cmd){
    case 'new':newTab();query.focus();break;
    case 'close':closeTab(active);break;
    case 'restore':{
      if(!closed.length){note('Нет закрытых вкладок');break}
      const t={...closed.shift(),id:++next,deferred:true};tabs.push(t);normalize();select(t);break;
    }
    case 'private':panel='';sidebar();send('private');break;
    case 'home':{
      if(!active.url){select(active);break}
      const home={id:++next,url:'',group:active.group,pinned:active.pinned};
      send('close',{id});tabs[tabs.indexOf(active)]=home;select(home);break;
    }
    case 'back':case 'forward':if(active[cmd])send(cmd,{id});break;
    case 'focus':send('focus');addr.focus();addr.select();break;
    case 'dismiss':panel='';addr.value=active.url;addr.blur();sidebar();break;
    case 'next':case 'prev':select(tabs[(tabs.indexOf(active)+(cmd==='prev'?-1:1)+tabs.length)%tabs.length]);break;
    case 'eco':prefs.eco=!prefs.eco;settings();tabs.forEach(armDiscard);save();sidebar();break;
    case 'star':
      if(!active.url)break;
      if(saved())prefs.bookmarks=prefs.bookmarks.filter(r=>r.url!==active.url);
      else prefs.bookmarks.unshift({url:active.url,title:active.title});
      save();render();break;
    case 'downloads':panel='';sidebar();send('downloads',{id});break;
    case 'reload':if(active.url)send(active.busy?'stop':'reload',{id});break;
    default:send(cmd,{id});
  }
}
document.addEventListener('click',e=>{
  const b=e.target.closest('[data-action]');
  if(b)run(b.dataset.action==='eco'?'memory':b.dataset.action);
  else if(panel&&e.target.closest('main'))run('dismiss');
});
$('#tabs').onwheel=e=>{$('#tabs').scrollLeft+=e.deltaY||e.deltaX};
$('#drag').onmousedown=e=>{if(e.button===0)send('drag')};
$('#drag').ondblclick=()=>send('max');
addr.onfocus=()=>addr.select();
addr.onblur=()=>{if(active)addr.value=active.url};
$('#omni').onsubmit=e=>{e.preventDefault();visit(addr.value)};
$('#search').onsubmit=e=>{e.preventDefault();visit(query.value)};
document.addEventListener('keydown',e=>{if(e.key==='Escape')run('dismiss')});
chrome.webview.addEventListener('message',({data:m})=>{
  if(m.event==='init'){
    updates=m.updates;updateStatus=m.status;incognito=m.private;domainCount=m.domains;if(m.picture)showPicture(m.picture);start(m.data);action('extensions').hidden=incognito;
    if(!incognito)extCommand('list');return;
  }
  if(extensionMessage(m))return;
  if(m.event==='picture'){finishPicture(m.ok);return}
  if(m.event==='passwords'){prefs.passwords=m.enabled;save();sidebar();return}
  if(m.event==='cleared'){sidebar();note(m.ok?'Пароли удалены':'Не удалось удалить пароли');return}
  if(m.event==='unloaded'){
    for(const t of tabs)if(m.ids.includes(t.id)){
      clearTimeout(t.sleepTimer);
      Object.assign(t,{asleep:false,deferred:true,busy:false,back:false,forward:false});
      if(active===t)select(t);
    }
    render();return;
  }
  if(m.event==='key'){run(m.cmd);return}
  if(m.event==='new'){newTab(m.url,!!m.background);return}
  if(m.event==='note'){note(m.text);return}
  const t=tabs.find(t=>t.id===m.id);
  if(!t)return;
  if(m.event==='close'){closeTab(t);return}
  if(m.event==='blocked'){
    t.blocked=m.count;
    if(t===active)refreshShield();
    return;
  }
  if(m.event==='sleep'){
    if(!!t.asleep===m.value||t.deferred)return;
    t.asleep=m.value;armDiscard(t);
  }
  if(m.event==='favicon'){
    if(m.url===t.url&&m.icon!==t.favicon){t.favicon=m.icon;rememberShortcut(m.url,m.icon);queuePaint(t)}
    return;
  }
  if(m.event==='state'){
    if(m.url&&m.url!==t.url&&t.favicon){
      try{if(new URL(t.url).origin!==new URL(m.url).origin)t.favicon=null}catch{t.favicon=null}
    }
    if(t.deferred)return;
    if(m.url)t.url=m.url;
    t.title=m.title;t.back=m.back;t.forward=m.forward;
    if(m.busy!==null)t.busy=m.busy;
    if(m.record&&m.url&&!incognito&&!m.url.startsWith('chrome-extension:')){
      prefs.history=[{title:t.title,url:t.url},...prefs.history.filter(r=>r.url!==t.url)].slice(0,350);
      save();
    }
  }
  queuePaint(t);
});
send('init');
