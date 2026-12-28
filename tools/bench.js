// Only included by bench.py in an isolated build.
const pause=ms=>new Promise(ok=>setTimeout(ok,ms));
(async()=>{
  while(!active)await pause(50);
  // Measure live documents only.
  if(!benchmarkBackground&&typeof armDiscard==='function')prefs.discardMinutes=0;
  await pause(9000);
  for(let i=1;i<=5;i++){
    newTab("http://127.0.0.1:PORT/page"+i,benchmarkBackground);
    await pause(1500);
  }
  if(benchmarkBackground)await pause(10000);
  else{
    await pause(40000);
    const times=[];
    for(const t of tabs.filter(t=>t.url)){
      const start=Date.now();select(t);send('probe-dom');await pause(500);
      times.push(Number(t.title.split(' ')[1])-start);
    }
    send('fixture',{times});
    await pause(3000);
  }
  send('quit');
})();
