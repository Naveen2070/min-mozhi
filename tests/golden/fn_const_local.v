module ConstLocal (
    input wire [(8)-1:0] a,
    output wire [(8)-1:0] result
);
    function automatic [(8)-1:0] add_offset;
        input [(8)-1:0] a;
        begin
            add_offset = (a + 8'd5);
        end
    endfunction
    assign result = add_offset(a);
endmodule

