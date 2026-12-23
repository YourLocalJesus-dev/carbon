// On-demand diagnostics. Only the explicitly submitted Console command runs JS.
((mode,query)=>{
 const rows=[]
 const line=(...v)=>rows.push(v.join('  ').slice(0,480))
 const ms=v=>Number.isFinite(v)?v.toFixed(1)+' ms':'—'
 const dim=e=>{const r=e.getBoundingClientRect();return Math.round(r.width)+' × '+Math.round(r.height)}
 const tag=e=>e.localName+(e.id?'#'+e.id:'')+Array.from(e.classList).slice(0,4).map(c=>'.'+c).join('')
 const path=s=>{try{const u=new URL(s);return /^https?:$/.test(u.protocol)?u.host+u.pathname:u.protocol}catch{return '—'}}
 try{
  if(mode==='Elements'||mode==='Styles'){
   const e=query?document.querySelector(query):document.body
   if(!e)line('No matching element.')
   else{
    line(tag(e),dim(e))
    if(mode==='Styles'){
     const s=getComputedStyle(e)
     for(const k of ['display','position','width','height','margin','border','padding','box-sizing','overflow','z-index','font','font-size','line-height','color','background-color','opacity','transform','animation-name','transition'])line(k,s.getPropertyValue(k))
    }else{
     const walk=(node,depth)=>{
      if(rows.length>200||depth>12)return
      if(!['style','script','noscript'].includes(node.localName)){
       line('   '.repeat(depth)+tag(node),node.getAttribute('role')||'')
       for(let c=node.firstElementChild;c&&rows.length<=200;c=c.nextElementSibling)walk(c,depth+1)
      }
     }
     walk(e,0)
     if(rows.length>200)line('More elements available. Enter a CSS selector to narrow the tree.')
    }
   }
  }else if(mode==='Network'){
   const all=performance.getEntriesByType('resource')
   const entries=all.filter(r=>path(r.name).toLowerCase().includes(query.toLowerCase()))
   line(entries.length+' resources • most recent 150 • size may be hidden or cached')
   for(const r of entries.slice(-150).reverse())line(r.initiatorType,ms(r.duration),r.transferSize?Math.ceil(r.transferSize/1024)+' KiB':'—',path(r.name))
  }else if(mode==='Timing'){
   line('Viewport',innerWidth+' × '+innerHeight,'at '+devicePixelRatio+'×')
   line('Document',document.readyState,document.getElementsByTagName('*').length+' nodes')
   const n=performance.getEntriesByType('navigation')[0]
   if(n){
    line('Time to first byte',ms(n.responseStart))
    line('DOM interactive',ms(n.domInteractive))
    line('Load event',n.loadEventEnd?ms(n.loadEventEnd):'Pending')
   }
   for(const e of performance.getEntriesByType('paint'))line(e.name,ms(e.startTime))
   const resources=performance.getEntriesByType('resource')
   line('Resources',resources.length,'•',Math.round(resources.reduce((n,r)=>n+(r.transferSize||0),0)/1024)+' KiB reported')
  }else if(mode==='Media'){
   const items=document.querySelectorAll('video,audio')
   if(!items.length)line('No video or audio elements in the main document.')
   for(const m of Array.from(items).slice(0,40)){
    line(tag(m),m.paused?'Paused':'Playing',m.muted?'Muted':'Volume '+Math.round(m.volume*100)+'%',m.currentTime.toFixed(1)+' s',m.playbackRate+'×')
    if(m.localName==='video'){
     const q=m.getVideoPlaybackQuality?.()
     line('Source',m.videoWidth+' × '+m.videoHeight,'• displayed',dim(m))
     if(q)line(q.totalVideoFrames+' frames',q.droppedVideoFrames+' dropped')
    }
    if(m.error)line('Media error',m.error.code)
   }
  }else if(mode==='Console'){
   const value=(0,eval)(query)
   line('›',query)
   if(value&&typeof value==='object'){
    try{rows.push(JSON.stringify(value,null,2)?.slice(0,15000)??String(value))}catch{line(String(value))}
   }else line(String(value))
  }
 }catch(err){line(String(err))}
 return encodeURIComponent(rows.join('\n').slice(0,24000).replace(/[\uD800-\uDFFF]/g,'�'))
})
