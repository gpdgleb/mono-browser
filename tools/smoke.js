// Loaded only in a temporary test binary, never in the user's profile.
const delay=ms=>new Promise(resolve=>setTimeout(resolve,ms));
const checks=[];
function assert(value,caseName){
  if(!value)throw new Error(caseName);
  checks.push(caseName);
}
async function until(predicate,label){
  for(let i=0;i<120;i++){
    if(predicate()){checks.push(label);return}
    await delay(50);
  }
  throw new Error('timeout: '+label);
}
(async()=>{
  try{
    await until(()=>!!active,'shell loaded');
    const original=JSON.stringify(prefs.links);
    const reorder=(a,b)=>{
      const dataTransfer=new DataTransfer();
      const source=$('#links').children[a].firstChild;
      const target=$('#links').children[b];
      const drag=type=>new DragEvent(type,{dataTransfer,bubbles:true,cancelable:true});
      source.dispatchEvent(drag('dragstart'));
      target.dispatchEvent(drag('dragover'));
      target.dispatchEvent(drag('drop'));
      source.dispatchEvent(drag('dragend'));
    };
    reorder(0,3);
    assert(prefs.links[3].name==='YouTube'&&$('#links').children[3].querySelector('span').textContent==='YouTube','shortcut drag');
    reorder(3,0);
    assert(JSON.stringify(prefs.links)===original,'shortcut drag back');
    $('.add-shortcut').click();
    await delay(280);
    const dialog=$('dialog'),bounds=dialog.getBoundingClientRect();
    assert(dialog.open&&Math.abs(bounds.left+bounds.width/2-innerWidth/2)<2&&dialog.scrollWidth===dialog.clientWidth,'centered shortcut editor');
    assert($('#link').getBoundingClientRect().top>$('#label').getBoundingClientRect().bottom&&$('#link').clientWidth>260,'stacked fields');
    $('#link').value='bad address';$('#edit').requestSubmit();
    assert(dialog.open&&$('#error').textContent,'invalid shortcut rejected');
    $('#link').value='example.com';$('#edit').requestSubmit();
    assert(!dialog.open&&prefs.links.at(-1).name==='example.com','add shortcut');
    const lastDelete=()=>[...document.querySelectorAll('.delete-shortcut')].at(-1).click();
    lastDelete();assert(JSON.stringify(prefs.links)===original,'remove shortcut');
    $('#toast button').click();assert(prefs.links.at(-1).name==='example.com','undo shortcut');
    edit(prefs.links.length-1);$('#remove').click();
    assert(JSON.stringify(prefs.links)===original,'remove from editor');
    const videoTab={url:'https://www.youtube.com/watch?v=sample'};
    const videoButton=makeTab(videoTab);paintTab(videoButton,videoTab);
    assert(videoButton.dataset.mark==='youtube','YouTube fallback');
    const sample=document.createElement('canvas');
    sample.width=16;sample.height=16;
    const ctx=sample.getContext('2d');ctx.fillStyle='red';ctx.fillRect(0,0,16,16);
    const blob=await new Promise(resolve=>sample.toBlob(resolve));
    await choosePicture(new File([blob],'red.png',{type:'image/png'}));
    await until(()=>customPicture,'custom picture');
    await portrait.decode();
    ctx.drawImage(portrait,0,0);
    const [r,g,b]=ctx.getImageData(1,1,1,1).data;
    assert(r>20&&r===g&&g===b,'monochrome');
    assert(portrait.getBoundingClientRect().right<=$('#search').getBoundingClientRect().left+1,'separate columns');
    applyPicture('');
    await until(()=>!customPicture&&portrait.src===originalPicture,'restore background');
    if(!incognito){
      extCommand('install');
      await until(()=>extensions.some(e=>e.name==='Mono QA'),'install ZIP');
      const ext=extensions.find(e=>e.name==='Mono QA');
      const state=()=>extensions.find(e=>e.id===ext.id);
      run('extensions');
      [...document.querySelectorAll('#items button')].find(b=>b.textContent==='Закрепить на панели').click();
      assert(!!$('#ext-pins button'),'pin extension');
      run('dismiss');
      extCommand('off',ext.id);await until(()=>!state().enabled,'extension off');
      extCommand('on',ext.id);await until(()=>state().enabled,'extension on');
      openExtension(state());await until(()=>active.title==='Mono Popup','extension popup');
      extCommand('memory');await delay(300);
      closeTab(active);extCommand('remove',ext.id);await until(()=>!state(),'extension remove');
    }
    if(testStore&&!incognito){
      const key=testAdblock?'gighmmpiobklfepjocnamgkkbiglidom':'eimadpbcbfnmbkopoojfekhnkhdbieeh';
      action('extensions').click();
      const storeLink=[...document.querySelectorAll('#items button')].find(b=>b.textContent==='Открыть Chrome Web Store');
      assert(storeLink&&storeLink.getBoundingClientRect().height>0,'Store menu button visible');
      const countBefore=tabs.length;
      storeLink.click();
      await until(()=>tabs.length===countBefore+1&&!panel&&!active.busy&&active.url.startsWith('https://chromewebstore.google.com/category/extensions')&&active.title,'Store menu navigation');
      visit('https://chromewebstore.google.com/detail/'+(testAdblock?'adblock':'dark-reader')+'/'+key);
      await until(()=>!$('#install-store').hidden&&!active.busy,'Store page');
      $('#install-store').click();
      for(let i=0;storeBusy&&i<2000;i++)await delay(100);
      await until(()=>extensions.some(e=>e.enabled&&e.id===key),'Store install '+$('#toast').textContent);
      assert($('#install-store').disabled,'Store installed');
      closeTab(active);extCommand('remove',key);
      await until(()=>!extensions.some(e=>e.id===key),'Store uninstall');
      for(const tab of [...tabs])if(tab.url)closeTab(tab);
      await delay(450);
      prefs.history=[];
    }
    const homeTab=active;
    const first=$('#tabs .tab');
    newTab();const second=active;
    assert(first===$('#tabs .tab'),'tab identity preserved');
    assert(!smooth()||$('#tabs .active').getAnimations().length>0,'motion starts');
    groupTab(second,'Work');
    groupTab(homeTab,'Work');
    assert($('#tabs .group')?.textContent.includes('Work'),'group');
    toggleGroup('Work');
    assert(!$('#tabs .tab'),'collapse');
    select(second);
    assert($('#tabs .active')&&$('#tabs .tab'),'expand on select');
    pin(second);assert(tabs[0]===second&&$('#tabs .pin'),'pin sorts first');
    tabOptions(second);assert($('.group-edit'),'group editor');
    run('dismiss');
    const base='http://127.0.0.1:PORT/';
    newTab(base+'later',true);
    const lazy=tabs.at(-1);
    assert(lazy.deferred&&!lazy.busy,'lazy background');
    visit(base+(incognito?'private':'normal'));
    await until(()=>active.title==='Mono test'&&!active.busy,'local navigation');
    await until(()=>active.blocked>0,'native blocker');
    await until(()=>!!active.favicon,'site favicon');
    prefs.links.push({name:'Local test',url:active.url});
    renderShortcuts();
    rememberShortcut(active.url,active.favicon);
    await until(()=>!!$('#links').children[prefs.links.length-1].querySelector('img')?.naturalWidth,'home icon from tab');
    const last=prefs.links.length-1;
    reorder(last,0);
    await until(()=>!!$('#links').children[0].querySelector('img')?.naturalWidth,'icon follows drag');
    removeShortcut(0);
    assert(!prefs.shortcutIcons[shortcutOrigin(active.url)],'unused icon removed');
    await until(()=>!!$('#tabs .active i img')?.naturalWidth,'render favicon');
    let screenState;
    chrome.webview.addEventListener('message',({data})=>{if(data.event==='screen-test')screenState=data});
    async function measure(on){
      screenState=null;send('screen-test',{on});
      for(let i=0;!screenState&&i<40;i++)await delay(50);
      return screenState;
    }
    if(incognito){send('max');await delay(550)}
    const before=await measure(true);
    await delay(850);
    const during=await measure(false);
    await delay(850);
    const after=await measure();
    assert(during.fills&&!during.bar,'fullscreen monitor '+JSON.stringify(during));
    assert(after.bar&&before.max===after.max&&String(before.outer)===String(after.outer),'restore geometry '+JSON.stringify(after));
    assert(incognito?!prefs.history.length:prefs.history.length===1,'history boundary');
    assert(!prefs.passwords,'no password prompts by default');
    assert(!incognito||!prefs.restore&&!prefs.pins.length,'private preferences');
    run('shield');
    assert(Number($('#hit-count').textContent)>0,'visible count');
    run('dismiss');
    if(!incognito){
      send('passwords',{enabled:true});
      await until(()=>prefs.passwords,'profile accepts native password setting');
      send('passwords',{enabled:false});
      await until(()=>!prefs.passwords,'disable password prompts');
      prefs.restore=true;save();
      prefs.allow=['127.0.0.1'];applyRules();
      visit(base+'allowed');
      await until(()=>!active.busy&&active.url.endsWith('allowed'),'exception page');
      assert(active.blocked===0,'site allow list');
      prefs.allow=[];applyRules();save();
    }
    select(lazy);
    await until(()=>lazy.title==='Mono test'&&!lazy.busy&&!lazy.deferred,'wake lazy tab');
    closeTab(lazy);run('restore');
    await until(()=>!active.busy&&active.url.endsWith('later'),'reopen');
    for(const cmd of ['settings','memory','tabs','menu']){
      run(cmd);assert(!$('#items').hidden&&$('#items').childElementCount>0,cmd);run('dismiss');
    }
    if(!incognito){
      pin(second);
      pin(homeTab);
      await delay(24000);await until(()=>second.asleep,'sleep');
      assert(canDiscard(second)&&!canDiscard(homeTab),'protect pinned tabs');
      run('memory');
      const release=[...document.querySelectorAll('#items button')].find(b=>b.textContent.includes('Выгрузить'));
      release.click();release.click();
      await until(()=>second.deferred&&!second.asleep,'release controller');
      select(second);
      await until(()=>!active.busy&&!active.deferred&&active.title==='Mono test','reload released');
    }
    send('fixture',{ok:true,checks,incognito});
  }catch(e){
    send('fixture',{ok:false,error:String(e),checks,incognito});
  }
  await delay(100);send('quit');
})();
