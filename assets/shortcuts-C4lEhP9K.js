import{n as e}from"./browser-z46rjwMn.js";var t=e()?`Cmd`:`Ctrl`,n=n=>[{title:`Image occlusion`,shortcuts:[[[`1`],`Select the Markup layer`],[[`2`],`Select the Clozes layer`],[[`Shift+C`],`Edit the cloze settings of the selected shape (Enter or Escape returns to the canvas)`],...n?[]:[[[`Shift+B`],`Change the background image`]],[[`?`],`Show these shortcuts`]]},{title:`Tools`,shortcuts:[[[`V`],`Select`],[[`R`],`Rectangle`],[[`E`],`Ellipse`],[[`L`],`Line`],[[`P`],`Path`],[[`Q`],`Freehand`],[[`T`],`Text`],[[`Z`],`Zoom (hold Shift to zoom out)`],[[`Escape`],`Cancel the current tool`]]},{title:`Edit`,shortcuts:[[[`${t}+Z`],`Undo`],[e()?[`Cmd+Shift+Z`,`Cmd+Y`]:[`Ctrl+Y`],`Redo`],[[`${t}+X`],`Cut`],[[`${t}+C`],`Copy`],[[`${t}+V`],`Paste`],[[`D`],`Duplicate the selected element`],[[`C`],`Duplicate the selected elements`],[[`Delete`,`Backspace`],`Delete the selection`],[[`G`],`Group the selected elements`],[[`B`],`Bold text`],[[`I`],`Italic text`]]},{title:`Selection`,shortcuts:[[[`A`,`${t}+A`],`Select everything in the current layer`],[[`Tab`,`Shift+O`],`Select the next element`],[[`Shift+Tab`,`Shift+P`],`Select the previous element`],[[`Arrows`],`Move by 1px`],[[`Shift+Arrows`],`Move by 10px`],[[`Alt+Arrows`],`Duplicate and move by 1px`],[[`Alt+Shift+Arrows`],`Duplicate and move by 10px`],[[`Ctrl+Left/Right`],`Rotate by 1°`],[[`Ctrl+Shift+Left/Right`],`Rotate by 5°`],[[`${t}+]`],`Bring forward`],[[`${t}+[`],`Send backward`]]},{title:`View`,shortcuts:[[[`${t}+Up`],`Zoom in`],[[`${t}+Down`],`Zoom out`],[[`Alt+Wheel`],`Zoom`],[[`Space+Drag`],`Pan`],[[`F`],`Wireframe mode`],[[`U`],`Edit the SVG source`],...n?[]:[[[`Shift+D`],`Document properties`]]]}],r=`
#spares_shortcuts {
  max-width: min(90vw, 40rem);
  max-height: 85vh;
  padding: 1rem 1.5rem;
  border: 1px solid var(--border-color);
  border-radius: 6px;
  font-family: sans-serif;
  font-size: 0.85rem;
}
#spares_shortcuts::backdrop { background: rgb(0 0 0 / 40%); }
#spares_shortcuts header { display: flex; justify-content: space-between; align-items: center; }
#spares_shortcuts h2 { margin: 0; font-size: 1.1rem; }
#spares_shortcuts table { border-collapse: collapse; width: 100%; }
#spares_shortcuts th { padding: 1rem 0 0.25rem; text-align: left; font-size: 0.95rem; }
#spares_shortcuts td { padding: 0.2rem 0.5rem 0.2rem 0; vertical-align: top; }
#spares_shortcuts td:first-child { white-space: nowrap; width: 1%; }
#spares_shortcuts kbd {
  padding: 0.05rem 0.3rem;
  border: 1px solid var(--border-color);
  border-radius: 3px;
  font-family: monospace;
}
`,i=e=>e.replace(/[&<>"]/g,e=>`&#${e.charCodeAt(0)};`),a=e=>{let t=document.createElement(`style`);t.textContent=r,document.head.appendChild(t);let a=document.createElement(`dialog`);return a.id=`spares_shortcuts`,a.innerHTML=`
    <header>
      <h2>Keyboard shortcuts</h2>
      <button type="button" aria-label="Close">✕</button>
    </header>
    <table>${n(e).map(({title:e,shortcuts:t})=>{let n=t.map(([e,t])=>`<tr><td>${e.map(e=>`<kbd>${i(e)}</kbd>`).join(` / `)}</td><td>${i(t)}</td></tr>`).join(``);return`<tr><th colspan="2">${i(e)}</th></tr>${n}`}).join(``)}</table>`,a.querySelector(`button`).addEventListener(`click`,()=>a.close()),a.addEventListener(`keydown`,e=>{e.key===`?`&&a.close()}),a.addEventListener(`click`,e=>{if(e.target===a){let t=a.getBoundingClientRect();e.clientX>=t.left&&e.clientX<=t.right&&e.clientY>=t.top&&e.clientY<=t.bottom||a.close()}}),a.addEventListener(`close`,()=>document.activeElement?.blur()),document.body.appendChild(a),()=>{a.open||a.showModal()}};export{a as t};