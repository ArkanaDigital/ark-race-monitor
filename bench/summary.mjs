import {readFileSync} from 'node:fs';

const p = (sorted, q) => sorted[Math.ceil(sorted.length * q / 100) - 1].toFixed(3);
console.log("workers,noise,decoder,fields,id_mismatch,cpu_mean_ms,cpu_p50_ms,cpu_p95_ms,cpu_p99_ms,wall_p50_ms,wall_p95_ms");
for (const workers of [1,4]) {
  for (const noise of ['0.12','0.28']) {
    for (const decoder of ['kp','play','lite']) {
      let mismatch = 0;
      const wall = [], cpu = [];
      for (const round of [1,2]) {
        for (let lane=0; lane<workers; lane++) {
          const path = `out/${workers}-${noise}-${round}-${decoder}-${lane}.txt`;
          const rows = readFileSync(path,'utf8').trim().split('\n');
          if (rows.length !== 195) throw Error(`Periksa sinkronisasi ${path}, jumlah ${rows.length}`);
          for (let i=15; i<rows.length; i++) {
            const [id,h,ms,work] = rows[i].split(' ').map(Number);
            if (h !== (decoder==='kp'?484:480) || !(work>0 && ms>0)) throw Error(path);
            if (id !== i+4) mismatch++;
            wall.push(ms);
            cpu.push(work);
          }
        }
      }
      cpu.sort((a,b)=>a-b);
      wall.sort((a,b)=>a-b);
      const mean = cpu.reduce((a,b)=>a+b,0)/cpu.length;
      console.log([workers,noise,decoder,cpu.length,mismatch,mean.toFixed(3),
        p(cpu,50),p(cpu,95),p(cpu,99),p(wall,50),p(wall,95)].join(','));
    }
  }
}
