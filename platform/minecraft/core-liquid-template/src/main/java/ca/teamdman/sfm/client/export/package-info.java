{% project_file_unless targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_20 %}


@ParametersAreNonnullByDefault
@MethodsReturnNonnullByDefault
@FieldsAreNonnullByDefault
package ca.teamdman.sfm.client.export;

{% case minecraft_version %}
{% when '1.20.1', '1.20.2', '1.20.3', '1.20.4', '1.21', '1.21.1' %}
import net.minecraft.FieldsAreNonnullByDefault;
import net.minecraft.MethodsReturnNonnullByDefault;
{% when '26.1.2' %}
import com.mojang.logging.annotations.FieldsAreNonnullByDefault;
import com.mojang.logging.annotations.MethodsReturnNonnullByDefault;
{% endcase %}

import javax.annotation.ParametersAreNonnullByDefault;