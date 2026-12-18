# modelinfo

Lists the tensors of a model file and prints the first values of each: `siq run -- model.safetensors` or `siq run -- model.gguf 16` (the second argument is how many values).
The file is mapped with `std.mmap` (not read into memory): the header is checked (`std.safetensors`, `std.gguf`) before anything is shown, and the values come from the
mapped pages: floats of any width, integers, and the GGUF quantisations `Q8_0`, `Q4_0`, `Q4_1`, `Q5_0` and `Q5_1` dequantised to `F32` as ggml does. A GGUF tensor of another
quantisation is listed with its size and no values. A damaged file is refused with the reason, never read past its end. See `siq topic models`.
