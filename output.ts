// Limit concurrent xterm parsing across sessions without delaying a lone write.
// Rust still owns the transport window and receives ACK only after actual parse.
type Write = (done: () => void) => void;
const pending: Write[] = [];
const channel = new MessageChannel();
let scheduled = false,
  active = 0;
function schedule() {
  if (scheduled || active >= 2 || !pending.length) return;
  scheduled = true;
  channel.port2.postMessage(0);
}
channel.port1.onmessage = () => {
  scheduled = false;
  const write = pending.shift();
  if (!write) return;
  active++;
  let finished = false;
  function done() {
    if (finished) return;
    finished = true;
    clearTimeout(timer);
    active--;
    schedule();
  }
  // A disposed terminal may drop callbacks. Never block other connections.
  const timer = setTimeout(done, 100);
  try {
    write(done);
  } catch (error) {
    done();
    throw error;
  }
  schedule();
};
export function queueOutput(write: Write) {
  pending.push(write);
  schedule();
}
