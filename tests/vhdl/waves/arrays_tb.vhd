-- Arrays the wave view has to show: a memory, an array of integers, an
-- array of an array, an array of records, and a memory inside a record.
-- One word changes every 10 ns.
library ieee;
use ieee.std_logic_1164.all;
use ieee.numeric_std.all;

entity arrays_tb is
end entity arrays_tb;

architecture sim of arrays_tb is
    type mem_t is array (0 to 7) of std_logic_vector(7 downto 0);
    type int_array_t is array (3 downto 0) of integer;
    type banks_t is array (0 to 1) of mem_t;
    type entry_t is record
        valid : std_logic;
        data  : unsigned(3 downto 0);
    end record;
    type table_t is array (0 to 1) of entry_t;
    type cache_t is record
        hit   : std_logic;
        lines : mem_t;
    end record;

    signal mem      : mem_t       := (others => x"00");
    signal mem_we   : std_logic   := '0';
    signal counts   : int_array_t := (others => 0);
    signal banks    : banks_t     := (others => (others => x"00"));
    signal entries  : table_t     := (others => ('0', "0000"));
    signal cache    : cache_t     := ('0', (others => x"00"));
begin
    stimulus : process
    begin
        for i in 0 to 7 loop
            wait for 10 ns;
            mem_we <= not mem_we;
            mem(i) <= std_logic_vector(to_unsigned(16 + i, 8));
            counts(i mod 4) <= -i;
            banks(1)(i) <= std_logic_vector(to_unsigned(160 + i, 8));
            entries(i mod 2) <= ('1', to_unsigned(i, 4));
            cache.lines(i) <= std_logic_vector(to_unsigned(200 + i, 8));
        end loop;
        wait;
    end process;
end architecture sim;
