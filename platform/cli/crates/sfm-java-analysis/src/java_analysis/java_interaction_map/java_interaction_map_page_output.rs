use facet::Facet;

#[derive(Facet, Clone, Copy, Debug, Eq, PartialEq)]
pub struct JavaInteractionMapPageOutput {
    pub region_offset: u64,
    pub returned_regions: u64,
    pub total_regions: u64,
    pub next_region_offset: Option<u64>,
    pub inventory_offset: u64,
    pub returned_inventory_files: u64,
    pub total_inventory_files: u64,
    pub next_inventory_offset: Option<u64>,
    pub encoded_bytes: u64,
}
