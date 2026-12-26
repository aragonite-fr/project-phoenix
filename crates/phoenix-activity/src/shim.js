(() => {
  const secret = "__SECRET__";
  const native = window.webkit?.messageHandlers?.ipc;
  const send = native ? native.postMessage.bind(native) : window.ipc.postMessage.bind(window.ipc);
  const stringify = JSON.stringify;
  const isArray = Array.isArray;
  const isInteger = Number.isInteger;
  const original = window.postMessage.bind(window);
  window.postMessage = (message, ...rest) => {
    if (isArray(message) && message.length === 2 && isInteger(message[0]) && message[0] >= 0 && message[0] <= 3) {
      send(secret + stringify([message[0], message[1]]));
      return;
    }
    original(message, ...rest);
  };
})();
