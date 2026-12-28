let storeBusy=false;
function storeId(){
  if(incognito||!active?.url)return;
  try{
    const u=new URL(active.url);
    if(u.origin==='https://chromewebstore.google.com'&&u.pathname.startsWith('/detail/'))
      return u.pathname.match(/[/]([a-p]{32})[/]?$/)?.[1];
  }catch{}
}
function paintStore(){
  const b=$('#install-store'),id=storeId();
  b.hidden=!id;
  if(!id)return;
  const existing=extensions.some(e=>e.id===id);
  b.disabled=storeBusy||existing;
  b.textContent=existing?'Установлено':storeBusy?'Проверка…':'Установить в Mono';
}
document.getElementById('install-store').onclick=()=>{
  const ext=storeId();
  if(!ext||storeBusy)return;
  storeBusy=true;paintStore();send('store',{ext});
};
let extensions=[],extMemory={},extSelected='';
function extCommand(action,ext=''){send('extensions',{action,ext})}
function extensionMessage(m){
  if(m.event==='storeError'||m.event==='storeCancel'){
    storeBusy=false;paintStore();
    note(m.event==='storeError'?'Загрузка или проверка не удалась. Нужен Manifest V3 до 32 МБ.':'Установка отменена');return true;
  }
  if(m.event==='extDone'&&storeBusy){
    storeBusy=false;paintStore();if(m.ok)note('Расширение установлено');
  }
  if(m.event==='extDone'){
    if(!m.ok){note('WebView2 отклонил действие');return true}
    extCommand('list');extCommand('memory');return true;
  }
  if(m.event==='extMemory')extMemory=m.totals;
  else if(m.event==='extensions'){
    extensions=m.items;paintStore();
    const pins=$('#ext-pins');pins.replaceChildren();
    for(const id of prefs.extPins||[]){
      const e=extensions.find(e=>e.id===id&&e.enabled);
      if(!e)continue;
      const b=document.createElement('button');b.title=e.name;
      extIcon(b,e);b.onclick=()=>openExtension(e);pins.append(b);
    }
  }else return false;
  if(panel==='extensions')sidebar();
  return true;
}
function extIcon(b,e){
  if(e.icon?.startsWith('data:image/png;base64,')){
    const img=new Image(19,19);img.src=e.icon;img.alt='';b.append(img);
  }else b.innerHTML=icon('puzzle');
}
function openExtension(e){
  if(e.enabled&&e.popup){
    const base='chrome-extension://'+e.id+'/';
    const url=new URL(e.popup,base).href;
    if(url.startsWith(base)){newTab(url);return}
  }
  panel='extensions';extSelected=e.id;sidebar();
}
function extensionPanel(add,para,line,list){
  if(incognito){para('В инкогнито расширения недоступны.');return}
  add('globe','Открыть Chrome Web Store','',()=>newTab('https://chromewebstore.google.com/category/extensions'));
  para('На странице расширения нажмите «Установить в Mono» рядом с адресом и подтвердите разрешения.');
  add('plus','Установить из папки или ZIP','',()=>extCommand('install'));
  para('Выберите manifest.json в папке или ZIP с расширением. Папку после установки не перемещайте.');
  const enabled=extensions.filter(e=>e.enabled).length;
  add('leaf','Обновить данные ОЗУ',enabled+' из '+extensions.length+' вкл.',()=>extCommand('memory'));
  para('Показана память отдельных процессов страниц расширений. Общие процессы и фоновые службы не учитываются. Отключите ненужные расширения, чтобы освободить память.');
  if(!extensions.length)para('Установленных расширений нет.');
  for(const e of extensions){
    line();
    const b=document.createElement('button');extIcon(b,e);
    const name=document.createElement('strong');name.textContent=e.name;b.append(name);
    b.onclick=()=>{extSelected=extSelected===e.id?'':e.id;sidebar()};list.append(b);
    const mb=extMemory[e.id];
    para([e.version,e.enabled?'Включено':'Отключено',mb?(mb/1048576).toFixed(1)+' МБ':'Нет данных об ОЗУ'].filter(Boolean).join(' · '));
    if(extSelected&&extSelected!==e.id)continue;
    add('tune',e.enabled?'Отключить':'Включить','',()=>extCommand(e.enabled?'off':'on',e.id));
    if(e.enabled&&e.popup)add('forward','Открыть в новой вкладке','',()=>openExtension(e));
    const pins=prefs.extPins||[];
    add('pin',pins.includes(e.id)?'Открепить':'Закрепить на панели','',()=>{
      prefs.extPins=pins.includes(e.id)?pins.filter(id=>id!==e.id):[...pins,e.id];
      save();extensionMessage({event:'extensions',items:extensions});
    });
    add('cross','Удалить','',function(){
      this.textContent='Подтвердить удаление';
      this.onclick=()=>{extSelected='';extCommand('remove',e.id)};
    });
  }
}
