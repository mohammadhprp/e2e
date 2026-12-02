(async () => {
  const a = new RTCPeerConnection({iceServers: []});
  const b = new RTCPeerConnection({iceServers: []});
  let timer;
  async function description(peer, offer) {
    await peer.setLocalDescription(offer);
    if (peer.iceGatheringState !== "complete") {
      await new Promise(resolve => peer.addEventListener("icegatheringstatechange", () => {
        if (peer.iceGatheringState === "complete") resolve();
      }));
    }
    return peer.localDescription;
  }
  async function exchange() {
    const received = new Promise(resolve => {
      b.ondatachannel = ({channel}) => { channel.onmessage = event => resolve(event.data); };
    });
    const channel = a.createDataChannel("probe");
    channel.onopen = () => channel.send("delivered");
    await b.setRemoteDescription(await description(a, await a.createOffer()));
    await a.setRemoteDescription(await description(b, await b.createAnswer()));
    return received;
  }
  try {
    return await Promise.race([exchange(), new Promise((_, reject) => {
      timer = setTimeout(() => reject(Error("WebRTC timeout")), 10000);
    })]);
  } finally { clearTimeout(timer); a.close(); b.close(); }
})()
