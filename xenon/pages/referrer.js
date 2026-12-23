const d=Object.getOwnPropertyDescriptor(Document.prototype,'referrer'),s=h=>h.split('.').slice(-2).join('.');
Object.defineProperty(Document.prototype,'referrer',{configurable:true,enumerable:true,get(){const r=d.get.call(this);try{return s(new URL(r).hostname)===s(location.hostname)?r:''}catch(e){return ''}}});
