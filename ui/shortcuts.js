// Reuse WebView2 icons, keyed by origin. Never send the path or query to an icon service.
function shortcutOrigin(url){
  try{return new URL(url).origin}catch{return ''}
}
function paintShortcut(button,site){
  const holder=button.querySelector('i'),origin=shortcutOrigin(site.url);
  const match=defaults.find(d=>shortcutOrigin(d.url)===origin);
  holder.dataset.brand=match?.name||'';
  if(match)holder.innerHTML=icon(match.name);
  else holder.textContent=(origin?new URL(origin).hostname:'').replace(/^www\./,'')[0]?.toUpperCase()||'•';
  const cached=prefs.shortcutIcons?.[origin];
  const src=cached?.startsWith('data:image/png;base64,')?cached:
    !incognito&&!match&&origin.startsWith('https://')?origin+'/favicon.ico':'';
  holder.dataset.source=src;
  if(!src)return;
  const img=new Image(28,28);
  img.draggable=false;img.alt='';img.referrerPolicy='no-referrer';img.decoding='async';
  img.onload=()=>{if(holder.dataset.source===src)holder.replaceChildren(img)};
  img.src=src;
}
function rememberShortcut(url,png){
  const origin=shortcutOrigin(url);
  if(!origin||!png?.startsWith('data:image/png;base64,')||!prefs.links.some(s=>shortcutOrigin(s.url)===origin))return;
  const cache=prefs.shortcutIcons??={};
  if(cache[origin]===png||png.length>24576)return;
  if(!cache[origin]&&Object.keys(cache).length>=40)delete cache[Object.keys(cache)[0]];
  cache[origin]=png;
  document.querySelectorAll('#links .shortcut').forEach((b,i)=>{
    const site=prefs.links[i];
    if(site&&shortcutOrigin(site.url)===origin)paintShortcut(b,site);
  });
  save();
}
function pruneShortcutIcons(){
  for(const origin of Object.keys(prefs.shortcutIcons||{})){
    if(!prefs.links.some(s=>shortcutOrigin(s.url)===origin))delete prefs.shortcutIcons[origin];
  }
}
let draggedShortcut=null;
function clearShortcutDrag(){
  draggedShortcut=null;
  for(const el of document.querySelectorAll('#links .link-wrap'))el.classList.remove('dragging','drop-target');
}
function moveShortcut(from,to){
  const links=prefs.links;
  if(from<0||to<0||from>=links.length||to>=links.length||from===to)return;
  const before=[...$('#links').children].map(el=>el.getBoundingClientRect());
  links.splice(to,0,links.splice(from,1)[0]);
  before.splice(to,0,before.splice(from,1)[0]);
  renderShortcuts();save();
  [...$('#links').children].forEach((el,i)=>{
    const was=before[i],now=el.getBoundingClientRect();
    if(was&&(was.left!==now.left||was.top!==now.top))
      animate(el,[{transform:'translate('+(was.left-now.left)+'px,'+(was.top-now.top)+'px)'},{transform:'none'}],175);
  });
  $('#links').children[to].firstChild.focus({preventScroll:true});
}
function wireShortcut(wrap,b,site,i){
  b.draggable=true;
  b.ondragstart=e=>{
    draggedShortcut=site;
    e.dataTransfer.effectAllowed='move';
    e.dataTransfer.setData('application/x-mono-shortcut',String(i));
    wrap.classList.add('dragging');
  };
  b.ondragend=clearShortcutDrag;
  b.onkeydown=e=>{
    if(e.shiftKey&&['ArrowLeft','ArrowRight'].includes(e.key)){
      e.preventDefault();e.stopPropagation();
      moveShortcut(i,i+(e.key==='ArrowRight'?1:-1));
    }
  };
}
function wireDrop(wrap,site){
  wrap.ondragover=e=>{
    if(!draggedShortcut||site===draggedShortcut)return;
    e.preventDefault();e.dataTransfer.dropEffect='move';wrap.classList.add('drop-target');
  };
  wrap.ondragleave=e=>{if(!wrap.contains(e.relatedTarget))wrap.classList.remove('drop-target')};
  wrap.ondrop=e=>{
    if(!draggedShortcut)return;
    e.preventDefault();
    const from=prefs.links.indexOf(draggedShortcut);
    clearShortcutDrag();
    moveShortcut(from,site?prefs.links.indexOf(site):prefs.links.length-1);
  };
}
