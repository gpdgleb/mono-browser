const paths = {
  puzzle:'M9 5H4v6a3 3 0 1 1 0 6v4h6a3 3 0 1 1 6 0h4v-6a3 3 0 1 0 0-6V5h-5a3 3 0 1 0-6 0Z',
  private:'M2 13h20M6 12l2-8 4 1 4-1 2 8M10 17a3 3 0 1 1-6 0 3 3 0 1 1 6 0Zm10 0a3 3 0 1 1-6 0 3 3 0 1 1 6 0Zm-10 0q2-2 4 0',
  shield:'M12 2 4 5v6q0 7 8 11 8-4 8-11V5Zm-4 9 3 3 5-6',
  shieldOff:'M5 5l7-3 8 3v6q0 3-1.5 5M4 9v2q0 7 8 11l4-2M2 2l20 20',
  key:'M15 3a6 6 0 1 1-1.4 11.8L7 21H3v-4l6.4-6.4A6 6 0 0 1 15 3Zm2 4h.1',
  pin:'m15 3 6 6m-7-5-5 6-5 1 9 9 1-5 6-6M8 16l-5 5',
  group:'M3 6a2 2 0 0 1 2-2h5l3 3h6a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2Z',
  chevron:'m9 6 6 6-6 6',
  trash:'M3 6h18M9 6V3h6v3M5 6l1 15h12l1-15M10 10v7m4-7v7',
  motion:'M3 6h10M2 12h7m-5 6h8m3-11 5 5-5 5',
  tabs:'M3 5h18v14H3zM3 10h18M10 5v5',
  
  plus:'M5 12h14M12 5v14', minus:'M5 12h14', cross:'m5 5 14 14M19 5 5 19',
  square:'M5 5h14v14H5z', back:'M20 12H4m7-7-7 7 7 7', forward:'M4 12h16m-7-7 7 7-7 7',
  reload:'M20 10a8 8 0 1 0 0 5M20 4v6h-6',
  home:'M3 10 12 3l9 7v10h-6v-7H9v7H3z',
  search:'M17.5 10.5a7 7 0 1 1-14 0 7 7 0 1 1 14 0Zm-2 5 5.5 5.5',
  star:'m12 2 3 6.4 7 .9-5.1 5 1.3 7L12 18l-6.2 3.3 1.3-7-5.1-5 7-.9Z',
  bookmark:'M6 3h12v18l-6-4-6 4Z',
  download:'M12 3v12m-5-5 5 5 5-5M4 16v4h16v-4',
  history:'M3 11a9 9 0 1 1 1.5 6M3 5v6h6m3-4v6l4 2',
  globe:'M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0ZM3 12h18M12 3q-8 9 0 18 8-9 0-18',
  leaf:'M20 3C15 7 4 2 4 13a7 7 0 0 0 7 7C22 20 20 9 20 3ZM3 21l12-12',
  tune:'M3 7h3m4 0h11M3 17h11m4 0h3M10 7a2 2 0 1 1-4 0 2 2 0 1 1 4 0Zm8 10a2 2 0 1 1-4 0 2 2 0 1 1 4 0Z',
  sleep:'M19 15A8 8 0 0 1 9 4a8.5 8.5 0 1 0 10 11Z',
  restore:'M3 3v6h6M3 9a9 9 0 1 1 1 9', check:'M4 13l5 5L20 6',
  lock:'M5 10h14v11H5zM8 10V7a4 4 0 0 1 8 0v3',
  warning:'M12 3 2 21h20ZM12 10v4m0 3v.3'
};
const shapes={
  brand:'<g fill="currentColor" stroke="none" transform="rotate(32 12 12)"><path d="M4 4.45A11 11 0 0 0 4 19.55Z M6 2.78Q7.7 1.65 9.5 1.29V22.71Q7.7 22.35 6 21.22Z M11.5 1.01Q13.3 .9 15 1.42V22.58Q13.3 23.1 11.5 22.99Z M17 2.2A11 11 0 0 1 17 21.8Z"/></g>',
  dots:'<g fill="currentColor" stroke="none"><circle cx="5" cy="12" r="1.6"/><circle cx="12" cy="12" r="1.6"/><circle cx="19" cy="12" r="1.6"/></g>',
  YouTube:'<path fill="currentColor" fill-rule="evenodd" stroke="none" d="M1 12C1 4 2 4 12 4S23 4 23 12 22 20 12 20 1 20 1 12ZM10 8.6v6.8l6-3.4Z"/>',
  GitHub:'<path fill="currentColor" stroke="none" d="M12 1a11 11 0 0 0-3.5 21.4c.5.2.8-.1.8-.5v-2c-3 .7-3.8-1.3-3.8-1.3-.5-1.3-1.2-1.6-1.2-1.6-1-.7 0-.7 0-.7 1 .1 1.6 1.1 1.6 1.1.9 1.6 2.5 1.2 3.4.9.1-.7.4-1.2.7-1.5-3.5-.4-5.1-2-5.1-5.5 0-1.2.4-2.3 1.2-3.1-.4-1-.3-2.2.1-3 1.1-.1 2.3.5 3.2 1.1a12 12 0 0 1 5.5 0c1-.7 2.2-1.2 3.1-1.1.5.9.5 2.1.1 3 .8.9 1.2 1.9 1.2 3.1 0 3.5-1.9 5.1-5.2 5.5.6.5.9 1.2.9 2.2v2.9c0 .4.3.7.8.5A11 11 0 0 0 12 1"/>',
  Wikipedia:'<text x="12" y="19" font-size="21" font-family="Georgia" stroke="none" fill="currentColor" text-anchor="middle">W</text>',
  Telegram:'<path fill="currentColor" stroke="none" d="M2 11.2 20.4 4q2-.7 1.6 1.7L19.2 20q-.3 1.7-2.1.6l-6.5-4.8q-.7-.6.1-1.4l7-6.6q.5-.7-.4-.3L7.5 14q-.7.4-1.6.1L2 12.8q-2-.8 0-1.6Z"/>',
  Reddit:'<circle cx="12" cy="12" r="10.7" fill="currentColor" stroke="none"/><g stroke="#272728" stroke-width="1.2"><path d="m12 10 1.2-5 3.5 1"/><circle cx="17" cy="6" r="1"/><ellipse cx="12" cy="13.4" rx="7" ry="4.7"/><path d="M6 11a1.6 1.6 0 1 0-1 2.3M18 11a1.6 1.6 0 1 1 1 2.3M9.7 15.3q2.3 1.4 4.6 0"/><path stroke-width="2" d="M9.3 12.6h.1m5.2 0h.1"/></g>'
};
function icon(key,fill=false){
  return '<svg aria-hidden="true" viewBox="0 0 24 24" fill="'+(fill?'currentColor':'none')+'" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">'+
    (Object.hasOwn(shapes,key)?shapes[key]:'<path d="'+(Object.hasOwn(paths,key)?paths[key]:paths.globe)+'"/>')+'</svg>';
}
