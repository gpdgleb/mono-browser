// The strip keeps its DOM nodes when the web engine sends a new title or URL.
const collapsed=new Set();
const motionQuery=matchMedia('(prefers-reduced-motion: reduce)');
const smooth=()=>prefs.motion&&!motionQuery.matches;
const ease='cubic-bezier(.2,.72,.2,1)';
const animate=(node,frames,ms=190)=>smooth()&&node.animate(frames,{duration:ms,easing:ease});
let tabTarget=null;
function normalize(){
  const groups=new Map();
  for(const t of tabs){
    if(t.pinned)t.group='';
    if(!t.group)continue;
    if(!groups.has(t.group))groups.set(t.group,[]);
    groups.get(t.group).push(t);
  }
  const ordered=tabs.filter(t=>t.pinned);
  for(const t of tabs){
    if(t.pinned)continue;
    if(!t.group)ordered.push(t);
    else if(groups.has(t.group)){ordered.push(...groups.get(t.group));groups.delete(t.group)}
  }
  tabs=ordered;
}
function tabOptions(t){
  tabTarget=t; panel='organize';sidebar();
}
function pin(t){
  t.pinned=!t.pinned;t.group='';armDiscard(t);
  normalize();render();revealActive();
}
function groupTab(t,name){
  t.group=name.trim().slice(0,24);
  if(t.group)t.pinned=false;
  armDiscard(t);
  collapsed.delete(t.group);
  normalize();render();revealActive();
}
function revealActive(){
  $('#tabs .active')?.scrollIntoView({behavior:smooth()?'smooth':'instant',block:'nearest',inline:'nearest'});
}
function toggleGroup(name){
  if(collapsed.has(name))collapsed.delete(name);
  else collapsed.add(name);
  render();
}
function makeTab(t){
  const el=document.createElement('div');
  el.className='tab';
  el.innerHTML='<i></i><span></span><button title="Закрыть вкладку">'+icon('cross')+'</button>';
  el.draggable=true;
  el.ondragstart=e=>{e.dataTransfer.setData('application/x-mono-tab',String(t.id));e.dataTransfer.effectAllowed='move'};
  el.ondragover=e=>e.preventDefault();
  el.ondrop=e=>{
    e.preventDefault();
    const from=tabs.findIndex(item=>item.id===Number(e.dataTransfer.getData('application/x-mono-tab')));
    const to=tabs.indexOf(t);
    if(from<0||from===to)return;
    const moving=tabs[from];
    if(!!moving.pinned!==!!t.pinned)return;
    moving.group=t.group;
    tabs.splice(to,0,tabs.splice(from,1)[0]);render();
  };
  el.onclick=e=>e.target.closest('button')?closeTab(t):select(t);
  el.oncontextmenu=e=>{e.preventDefault();tabOptions(t)};
  el.onauxclick=e=>{if(e.button===1)closeTab(t)};
  return el;
}
function paintTab(el,t){
  const title=t.title||t.url||'Новая вкладка';
  const mark=t.asleep||t.deferred?'sleep':t.pinned?'pin':t.busy?'loading':'globe';
  el.classList.toggle('active',active===t);
  el.classList.toggle('pin',!!t.pinned);
  el.classList.toggle('member',!!t.group);
  let host='';
  try{host=new URL(t.url).hostname}catch{}
  const youtube=host==='youtu.be'||host==='youtube.com'||host.endsWith('.youtube.com');
  if(t.favicon){
    const holder=el.firstChild;
    if(el.dataset.mark!=='favicon'||holder.firstChild?.src!==t.favicon){
      const img=new Image(16,16);img.alt='';img.src=t.favicon;
      holder.replaceChildren(img);el.dataset.mark='favicon';
    }
  }else if(youtube){
    if(el.dataset.mark!=='youtube'){el.firstChild.innerHTML=icon('YouTube');el.dataset.mark='youtube'}
  }else if(mark==='pin'&&t.url){
    try{
      el.dataset.mark='letter';el.firstChild.textContent=new URL(t.url).hostname.replace(/^www\./,'')[0].toUpperCase();
    }catch{el.firstChild.innerHTML=icon('pin')}
  }else if(el.dataset.mark!==mark){
    el.dataset.mark=mark;
    el.firstChild.innerHTML=mark==='loading'?'<b class="spinner"></b>':icon(mark);
  }
  if(el.children[1].textContent!==title)el.children[1].textContent=title;
  el.title=(t.group?t.group+' · ':'')+title+'\nПравая кнопка — закрепить или сгруппировать';
}
function strip(){
  const root=$('#tabs'),plus=action('new');
  const nodes=new Map([...root.children].map(n=>[n.dataset.key,n]));
  const plan=[],seen=new Set();
  for(const t of tabs){
    const g=t.group;
    if(g&&!seen.has(g)){
      seen.add(g);
      plan.push({key:'g'+g,g});
    }
    if(!g||!collapsed.has(g))plan.push({key:'t'+t.id,t});
  }
  const changed=nodes.size!==plan.length||plan.some((p,i)=>root.children[i]?.dataset.key!==p.key||!!p.t?.pinned!==!!root.children[i]?.classList.contains('pin'));
  const before=new Map();
  if(changed&&smooth()){
    for(const n of [...nodes.values(),plus])before.set(n,n.getBoundingClientRect());
  }
  const kept=new Set();
  for(const [i,{key,t,g}] of plan.entries()){
    let el=nodes.get(key);
    if(!el){
      if(t)el=makeTab(t);
      else{
        el=document.createElement('button');el.className='group';
        el.innerHTML=icon('chevron')+'<b></b><small></small>';
        el.children[1].textContent=g;
        el.onclick=()=>toggleGroup(g);
      }
      el.dataset.key=key;
    }
    if(t)paintTab(el,t);
    else{
      const folded=collapsed.has(g);
      el.classList.toggle('folded',folded);
      el.classList.toggle('active',folded&&active.group===g);
      el.lastChild.textContent=folded?tabs.filter(item=>item.group===g).length:'';
      el.title=(folded?'Развернуть ':'Свернуть ')+g;
    }
    if(root.children[i]!==el)root.insertBefore(el,root.children[i]||null);
    kept.add(el);
  }
  for(const node of nodes.values()){
    if(kept.has(node))continue;
    const old=before.get(node);
    node.remove();
    if(old&&old.left>40&&old.right<plus.getBoundingClientRect().right+250){
      node.classList.add('leaving');node.removeAttribute('data-key');
      Object.assign(node.style,{left:old.left+'px',top:old.top+'px',width:old.width+'px'});
      document.body.append(node);
      const exit=animate(node,[{opacity:.78},{opacity:0,transform:'translateY(6px) scale(.92)'}],130);
      if(exit)exit.onfinish=()=>node.remove();else node.remove();
    }
  }
  if(!changed||!smooth())return;
  const after=[...kept,plus].map(el=>[el,el.getBoundingClientRect()]);
  for(const [el,rect] of after){
    const old=before.get(el);
    if(!old&&el!==plus){
      animate(el,[{opacity:0,transform:'translateY(8px) scale(.91)'},{opacity:1,transform:'none'}],240);
    }else if(old&&Math.abs(old.x-rect.x)>1){
      el.getAnimations().filter(a=>a.id==='move').forEach(a=>a.cancel());
      const a=animate(el,[{transform:'translateX('+(old.x-rect.x)+'px)'},{transform:'none'}],220);
      if(a)a.id='move';
    }
  }
}
function organize(list,add,para,line){
  const t=tabTarget;
  if(!tabs.includes(t)){run('dismiss');return}
  const title=document.createElement('div');title.className='site';
  title.textContent=t.title||t.url||'Новая вкладка';list.append(title);
  add('pin',t.pinned?'Открепить вкладку':'Закрепить вкладку',t.pinned?'✓':'',()=>pin(t));
  line();
  const form=document.createElement('form');form.className='group-edit';
  form.innerHTML='<input aria-label="Имя группы" maxlength="24" required placeholder="Название группы"><button class="primary" title="Добавить в группу">'+icon('check')+'</button>';
  form.firstChild.value=t.group||'';
  form.onsubmit=e=>{e.preventDefault();if(form.firstChild.value.trim())groupTab(t,form.firstChild.value)};
  list.append(form);
  para('Введите название новой группы или выберите существующую. Щелчок по названию на панели свернёт группу.');
  for(const g of new Set(tabs.map(item=>item.group).filter(Boolean))){
    add('group',g,t.group===g?'✓':'',()=>groupTab(t,g));
  }
  if(t.group){
    line();
    add('minus','Убрать из группы','',()=>groupTab(t,''));
    add('tabs','Разгруппировать все вкладки','',()=>{
      const name=t.group;collapsed.delete(name);
      for(const item of tabs)if(item.group===name)item.group='';
      render();
    });
  }
}
