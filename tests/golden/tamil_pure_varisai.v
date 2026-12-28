module varisai #(
    parameter akalam = 8,
    parameter aazham = 4
) (
    input wire katikai,
    input wire miill,
    input wire nuzhai,
    input wire niikku,
    input wire [(akalam)-1:0] tharavu,
    output wire nirraivu,
    output wire kaali,
    output wire [(akalam)-1:0] vellitharavu
);
    function integer clog2;
        input integer value;
        integer i;
        begin
            if (value <= 1) clog2 = 1;
            else begin
                clog2 = 0;
                for (i = value - 1; i > 0; i = i >> 1) clog2 = clog2 + 1;
            end
        end
    endfunction
    reg [(akalam)-1:0] kallam [0:(aazham)-1];
    reg [(clog2(aazham))-1:0] mun;
    reg [(clog2(aazham))-1:0] pin;
    reg [((clog2(aazham) + 1))-1:0] thokai;
    // NOTE: the `initial` memory-init loop(s) below are simulation/FPGA-only — an ASIC flow has no defined power-on RAM content and will not honor them. Add an explicit clocked load/reset path if this design targets ASIC.
    integer __mimz_kallam_i;
    initial for (__mimz_kallam_i = 0; __mimz_kallam_i < (aazham); __mimz_kallam_i = __mimz_kallam_i + 1) kallam[__mimz_kallam_i] = 0;
    // NOTE (BUG-65, docs/audit/bugs.md): the `initial` register-init line(s) below are simulation/FPGA-only - an ASIC flow has no defined power-on default and will not honor them. The synchronous reset below still applies regardless.
    initial mun = 0;
    initial pin = 0;
    initial thokai = 0;
    wire [(akalam)-1:0] __mimz_kallam_oob;
    assign __mimz_kallam_oob = 0;
    assign vellitharavu = (((mun) < (aazham)) ? kallam[mun] : __mimz_kallam_oob);
    assign nirraivu = (thokai == aazham);
    assign kaali = (thokai == 0);
    always @(posedge katikai) begin
        if (miill) begin
            pin <= 0;
            mun <= 0;
            thokai <= 0;
        end else begin
            if ((nuzhai && (thokai != aazham))) begin
                if ((pin) < (aazham)) kallam[pin] <= tharavu;
                if ((pin == (aazham - 1))) begin
                    pin <= 0;
                end else begin
                    pin <= (pin + 2'd1);
                end
                if ((niikku && (thokai != 0))) begin
                    if ((mun == (aazham - 1))) begin
                        mun <= 0;
                    end else begin
                        mun <= (mun + 2'd1);
                    end
                end else begin
                    thokai <= (thokai + 3'd1);
                end
            end else begin
                if ((niikku && (thokai != 0))) begin
                    if ((mun == (aazham - 1))) begin
                        mun <= 0;
                    end else begin
                        mun <= (mun + 2'd1);
                    end
                    thokai <= (thokai - 3'd1);
                end
            end
        end
    end
endmodule

