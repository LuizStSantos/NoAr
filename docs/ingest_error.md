**Live sources on an unstable network**
================

NoAr does not receive encoders itself: it reads each live from an ingest
server such as MediaMTX ([External live sources](live_ingest.md)). On an
unstable network, two links can fail: the encoder's link to the ingest
server, and the ingest server's link to NoAr. Either way, NoAr sees the live
signal drop.

## What NoAr does

- **The channel stays on air.** The output never stops for a live source:
  while the signal is gone, the channel's filler (or black) airs.
- **It tries again.** NoAr keeps calling the source for the event's retry
  time (`retry_seconds`, two minutes by default). When the source answers
  within that time, the live comes back on air; after it, the programme
  continues as the event says (on the clock or where it stopped).
- **Half a signal counts as lost.** A live that keeps sending one track but
  stops sending the other for 6 s is opened again: sound alone does not keep
  a live with a picture on air.
- **The report says so.** In the [Report](report.md), a live that lost its
  signal ends with the reason `signal_lost`, and the log shows each retry.

See [Scheduler](scheduler.md) for how lives are set up and timed.

## Making the live sturdier

- **On the encoder**, prefer SRT on lossy links and raise its latency: SRT
  sends lost packets again within that time. Check the unit your encoder
  uses for `latency` (some take milliseconds, others microseconds).
- **On the ingest server**, let a publisher stay silent a little longer
  before it is dropped. In MediaMTX, `readTimeout` (10 s by default) is how
  long it waits for data from a publisher.
- **For NoAr**, a longer `retry_seconds` on the live event waits longer for
  the signal before giving the air back to the programme.
- **Between the ingest server and NoAr**, NoAr reads an SRT live with 1 s of
  latency unless its address sets `latency` (in microseconds). A live that
  still breaks up over a poor link can take more, such as `latency=2000000`.

## Testing it

The Linux tool `tc` can simulate a bad network on the link you want to test,
for example on the machine that runs the encoder or the ingest server:

1. Start the ingest server, the encoder and NoAr, with a live event on air.
2. Lose most packets: `tc qdisc add dev eth0 root netem loss 70%`
3. Watch the Player: after a few seconds the filler airs and the log shows
   NoAr trying again.
4. Remove the rule: `tc qdisc delete dev eth0 root`. Within the retry time,
   the live comes back on air.

Replace `eth0` with the network interface of that machine.

References:
- [Simulate delayed and dropped packets on Linux](https://stackoverflow.com/questions/614795/simulate-delayed-and-dropped-packets-on-linux)
- [MediaMTX configuration](https://github.com/bluenviron/mediamtx#configuration)
