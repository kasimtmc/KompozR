//! Decodes the Theora stream of an Ogg file into raw planar frames (the visible picture, FFmpeg's `rawvideo`
//! layout): `cargo run -p kompoz-theora --example theora_to_yuv -- in.ogv out.yuv`. For comparing with other
//! decoders.

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let [_, input, output] = args.as_slice() else {
        eprintln!("usage: theora_to_yuv in.ogv out.yuv");
        std::process::exit(2);
    };
    let data = std::fs::read(input).expect("read the input");
    let mut ogg = kompoz_theora::ogg::OggReader::new();
    ogg.push(&data);
    let (serial, headers) = ogg.theora_headers().expect("a Theora stream");
    let mut decoder =
        kompoz_theora::TheoraDecoder::new(headers.iter().map(|h| h.as_slice())).expect("the Theora headers");
    let mut out = Vec::new();
    let mut count = 0usize;
    while let Some(packet) = ogg.next_packet() {
        if packet.serial == serial {
            let frame = decoder.decode(&packet.data).unwrap_or_else(|e| panic!("frame {count}: {e}"));
            out.extend_from_slice(&frame.to_packed_visible());
            count += 1;
        }
    }
    std::fs::write(output, out).expect("write the output");
}
